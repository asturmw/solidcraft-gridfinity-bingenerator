//! Bin Maker: one Gridfinity bin as ordinary SolidCraft features, driven by user parameters.
//!
//! Every sketch corner has to name a parameter. SolidCraft only pins a corner whose expression
//! does; a corner given as a plain number is free, and drifts when a parameter changes the size.

wit_bindgen::generate!({ path: "wit", world: "command-dialog-plugin" });

use craft::plugin::commands;
use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
use exports::craft::plugin::dialog_provider::Guest as DialogGuest;
use exports::craft::plugin::entry::Guest;
use serde_json::{Value, json};

const PITCH: f64 = 42.0;
const UNIT: f64 = 7.0;
/// Top of the feet, where the body begins.
const FEET: f64 = 4.75;
/// Outer corner radius of the body.
const RADIUS: f64 = 3.75;
/// How far the stacking lip reaches in from the outside of the body.
const LIP: f64 = 2.6;
/// Straight part of the lip below the rim, under it a 45 degree slope back to the wall.
const LIP_BELOW: f64 = 1.2;
const LIP_ABOVE: f64 = 4.0;

const PITCH_NAME: &str = "Gridfinity_Pitch";
const GAP_NAME: &str = "Gridfinity_Gap";

type Result<T> = std::result::Result<T, PluginError>;

struct Plugin;

impl Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String> {
        let params: Value = serde_json::from_str(&params).map_err(|e| invalid("params", e.to_string()))?;
        match entry.as_str() {
            "bin" => Ok(build(&Bin::read(&params)?)?.to_string()),
            _ => Err(invalid("entry", format!("no entry `{entry}`"))),
        }
    }
}

/// Called while the form is open, after every change, with the values shown so far.
impl DialogGuest for Plugin {
    fn update_fields(entry: String, values: String) -> Result<String> {
        let values: Value = serde_json::from_str(&values).map_err(|e| invalid("values", e.to_string()))?;
        let hint = if entry == "bin" { height_hint(&values) } else { None };
        Ok(hint.map_or_else(|| json!({}), |hint| json!({"height": {"hint": hint}})).to_string())
    }
}

export!(Plugin);

/// The line under the height field. None while the field is empty.
fn height_hint(values: &Value) -> Option<String> {
    let body = values["height"].as_i64()? as f64 * UNIT;
    Some(if values["stackable"].as_bool().unwrap_or(true) {
        format!("Total height ({} mm, with the {LIP_ABOVE} mm lip)", body + LIP_ABOVE)
    } else {
        format!("Total height ({body} mm)")
    })
}

struct Bin {
    length: i64,
    width: i64,
    height: i64,
    stackable: bool,
    magnets: bool,
    inside: Option<Inside>,
}

struct Inside {
    wall: f64,
    floor: f64,
    columns: i64,
    rows: i64,
}

impl Bin {
    fn read(p: &Value) -> Result<Bin> {
        let flag = |key: &str, default: bool| p[key].as_bool().unwrap_or(default);
        let bin = Bin {
            length: whole(p, "length", 2, 1, 20)?,
            width: whole(p, "width", 1, 1, 20)?,
            height: whole(p, "height", 3, 2, 30)?,
            stackable: flag("stackable", true),
            magnets: flag("magnets", false),
            inside: if flag("solid", false) {
                None
            } else {
                Some(Inside {
                    wall: number(p, "wall", 1.2, 0.8, 3.0)?,
                    floor: number(p, "floor", 1.25, 0.6, 20.0)?,
                    columns: whole(p, "columns", 1, 1, 20)?,
                    rows: whole(p, "rows", 1, 1, 20)?,
                })
            },
        };
        if let Some(inside) = &bin.inside {
            inside.check(&bin)?;
        }
        Ok(bin)
    }
}

impl Inside {
    fn check(&self, bin: &Bin) -> Result<()> {
        // A compartment needs a straight side between its rounded corners.
        let least = (2.0 * (RADIUS - self.wall) + 1.0).max(5.0);
        for (field, count, units) in [("columns", self.columns, bin.length), ("rows", self.rows, bin.width)] {
            let inner = units as f64 * PITCH - 0.5 - 2.0 * self.wall;
            let most = ((inner + self.wall) / (least + self.wall)).floor() as i64;
            if count > most {
                return Err(invalid(field, format!("at most {most} compartments fit here with {} mm walls", self.wall)));
            }
        }
        let depth = bin.height as f64 * UNIT - FEET - self.floor - if bin.stackable { self.below_rim() } else { 0.0 };
        if depth < 1.0 {
            return Err(invalid("floor", format!("a floor of {} mm leaves no room inside a bin {} units high", self.floor, bin.height)));
        }
        Ok(())
    }

    /// Whether the wall is too thin to carry the lip, so the lip needs a slope under it.
    fn needs_support(&self) -> bool {
        self.wall < LIP - 0.05
    }

    /// How far the lip and the slope under it reach down into the bin.
    fn below_rim(&self) -> f64 {
        if self.needs_support() { LIP_BELOW + LIP - self.wall } else { 0.0 }
    }
}

/// The features made for one bin: every id goes into the bin's timeline folder.
struct Maker {
    name: String,
    features: Vec<i64>,
}

impl Maker {
    fn parameter(&self, key: &str, expression: String, unit: &str, comment: &str) -> Result<()> {
        run("parameters.add", json!({"name": format!("{}_{key}", self.name), "expression": expression, "unit": unit, "comment": comment}))?;
        Ok(())
    }

    /// Draws one closed shape per call of `draw` in a new sketch and returns the sketch's id.
    fn sketch(&mut self, label: &str, z: &str, draw: impl FnOnce() -> Result<()>) -> Result<i64> {
        let made = run("sketch.create", json!({"plane": "XY", "offset": z, "name": format!("{} {label} sketch", self.name)}))?;
        let id = id_of(&made, "sketch", "sketch.create")?;
        draw()?;
        run("sketch.finish", json!({}))?;
        self.features.push(id);
        Ok(id)
    }

    /// Returns the feature's name, which is how a pattern refers to it.
    fn extrude(&mut self, label: &str, sketch: i64, distance: &str, taper: i64, operation: &str) -> Result<String> {
        let mut args = json!({"sketch": sketch, "distance": distance, "operation": operation, "name": format!("{} {label}", self.name)});
        if operation == "new" {
            args["body_name"] = json!(self.name);
        } else {
            args["targets"] = json!([self.name]);
        }
        if operation == "join" {
            args["touching"] = json!("one_body");
        }
        if taper != 0 {
            args["taper"] = json!(taper);
        }
        let made = run("solid.extrude", args)?;
        self.features.push(id_of(&made, "feature", "solid.extrude")?);
        made["name"].as_str().map(String::from).ok_or_else(|| failed("solid.extrude", "its reply has no `name`".into()))
    }

    /// A rounded rectangle `inset` inside the bin's outer grid lines, extruded up from `z`.
    #[allow(clippy::too_many_arguments)]
    fn outline(&mut self, label: &str, z: &str, inset: &str, radius: &str, distance: &str, taper: i64, operation: &str) -> Result<()> {
        let n = self.name.clone();
        let far = |units: &str| format!("{n}_{units}*{PITCH_NAME} - ({inset})");
        let sketch = self.sketch(label, z, || rectangle([inset, inset], [&far("Length"), &far("Width")], radius))?;
        self.extrude(label, sketch, distance, taper, operation)?;
        Ok(())
    }

    fn pattern(&mut self, label: &str, features: &[String], counts: [&str; 2], spacings: [&str; 2]) -> Result<()> {
        let made = run("solid.pattern.rectangular", json!({
            "features": features, "name": format!("{} {label}", self.name),
            "dir1": [1, 0, 0], "count1": format!("{}_{}", self.name, counts[0]), "spacing1": spacings[0],
            "dir2": [0, 1, 0], "count2": format!("{}_{}", self.name, counts[1]), "spacing2": spacings[1],
        }))?;
        self.features.push(id_of(&made, "feature", "solid.pattern.rectangular")?);
        Ok(())
    }
}

fn build(bin: &Bin) -> Result<Value> {
    let parameters = run("parameters.list", json!({}))?;
    let known: Vec<&str> = parameters["parameters"].as_array().into_iter().flatten().filter_map(|p| p["name"].as_str()).collect();
    let measured = run("inspect.measure", json!({}))?;
    let bodies: Vec<&Value> = measured["bodies"].as_array().into_iter().flatten().collect();

    let taken = |name: &str| {
        let prefix = format!("{name}_");
        known.iter().any(|k| k.starts_with(&prefix)) || bodies.iter().any(|b| b["name"] == name)
    };
    let name = (1..).map(|i| format!("Bin{i}")).find(|n| !taken(n)).unwrap_or_default();
    let shift = free_column(&bodies, bin);

    for (shared, value, comment) in [
        (PITCH_NAME, "42 mm", "Gridfinity grid size. Bins only fit standard baseplates at 42 mm"),
        (GAP_NAME, "0.25 mm", "Room on each side between a bin and its grid cell"),
    ] {
        if !known.contains(&shared) {
            run("parameters.add", json!({"name": shared, "expression": value, "unit": "mm", "comment": comment}))?;
        }
    }

    let mut m = Maker { name: name.clone(), features: Vec::new() };
    m.parameter("Length", bin.length.to_string(), "", "Length in units of 42 mm, whole numbers")?;
    m.parameter("Width", bin.width.to_string(), "", "Width in units of 42 mm, whole numbers")?;
    m.parameter("Height", bin.height.to_string(), "", "Height in units of 7 mm, without the stacking lip")?;
    let top = format!("{name}_Height*{UNIT} mm");

    m.outline("body", &format!("{FEET} mm"), GAP_NAME, &format!("{RADIUS} mm"), &format!("{top} - {FEET} mm"), 0, "new")?;
    if let Some(inside) = &bin.inside {
        compartments(&mut m, inside, bin.stackable, &top)?;
    }
    let mut folders = Vec::new();
    if bin.stackable {
        let from = m.features.len();
        lip(&mut m, bin.inside.as_ref(), &top)?;
        let lip: Vec<i64> = m.features.split_off(from);
        let made = run("timeline.group", json!({"name": format!("{name} stacking lip"), "features": lip}))?;
        folders.push(id_of(&made, "group", "timeline.group")?);
    }
    // Last, because every feature after the feet has to work through all of their faces.
    feet(&mut m, bin.magnets)?;
    if shift > 0 {
        let moved = run("solid.move", json!({"bodies": [name], "translate": [format!("{shift}*{PITCH_NAME}"), 0, 0], "name": format!("{name} position")}))?;
        m.features.push(id_of(&moved, "feature", "solid.move")?);
    }
    run("timeline.group", json!({"name": name, "features": m.features, "groups": folders}))?;

    let lip = if bin.stackable { LIP_ABOVE } else { 0.0 };
    Ok(json!({
        "body": name,
        "stackable": bin.stackable,
        "size_mm": [bin.length as f64 * PITCH - 0.5, bin.width as f64 * PITCH - 0.5, bin.height as f64 * UNIT + lip],
    }))
}

/// One foot under the first cell, repeated for every other cell.
fn feet(m: &mut Maker, magnets: bool) -> Result<()> {
    let mut foot = Vec::new();
    for (label, z, inset, radius, height, taper) in [
        ("foot top", 2.6, 2.15, 1.6, 2.15, 45),
        ("foot middle", 0.8, 2.15, 1.6, 1.8, 0),
        ("foot bottom", 0.0, 2.95, 0.8, 0.8, 45),
    ] {
        let near = format!("{GAP_NAME} + {inset} mm");
        let far = format!("{PITCH_NAME} - {GAP_NAME} - {inset} mm");
        let sketch = m.sketch(label, &format!("{z} mm"), || rectangle([&near, &near], [&far, &far], &format!("{radius} mm")))?;
        foot.push(m.extrude(label, sketch, &format!("{height} mm"), taper, "join")?);
    }
    if magnets {
        m.parameter("Magnet_diameter", "6.5 mm".into(), "mm", "Hole for a 6 mm magnet")?;
        m.parameter("Magnet_depth", "2.4 mm".into(), "mm", "Hole for a 2 mm magnet")?;
        let (diameter, depth) = (format!("{}_Magnet_diameter", m.name), format!("{}_Magnet_depth", m.name));
        let sketch = m.sketch("magnet holes", "0 mm", || {
            for (x, y) in [("-", "-"), ("+", "-"), ("-", "+"), ("+", "+")] {
                let at = |sign: &str| format!("{PITCH_NAME}/2 {sign} 13 mm");
                run("sketch.circle.center", json!({"center": [at(x), at(y)], "diameter": diameter}))?;
            }
            Ok(())
        })?;
        foot.push(m.extrude("magnet holes", sketch, &depth, 0, "cut")?);
    }
    m.pattern("feet", &foot, ["Length", "Width"], [PITCH_NAME, PITCH_NAME])
}

/// One compartment in the corner, repeated in columns and rows. The dividers are what is left.
fn compartments(m: &mut Maker, inside: &Inside, stackable: bool, top: &str) -> Result<()> {
    let range = match (stackable, inside.needs_support()) {
        (true, true) => "Wall and divider thickness, 0.8 to 2.5 mm",
        (true, false) => "Wall and divider thickness, 2.6 to 3 mm",
        (false, _) => "Wall and divider thickness, 0.8 to 3 mm",
    };
    m.parameter("Wall", format!("{} mm", inside.wall), "mm", range)?;
    m.parameter("Floor", format!("{} mm", inside.floor), "mm", "Floor thickness above the feet")?;
    m.parameter("Columns", inside.columns.to_string(), "", "Compartments along the length")?;
    m.parameter("Rows", inside.rows.to_string(), "", "Compartments along the width")?;

    let n = m.name.clone();
    let near = format!("{GAP_NAME} + {n}_Wall");
    let size = |units: &str, count: &str| {
        format!("(({n}_{units}*{PITCH_NAME} - 2*({near}) - ({n}_{count} - 1)*{n}_Wall)/{n}_{count})")
    };
    let (x, y) = (size("Length", "Columns"), size("Width", "Rows"));
    let sketch = m.sketch("compartment", &format!("{FEET} mm + {n}_Floor"), || {
        rectangle([&near, &near], [&format!("{near} + {x}"), &format!("{near} + {y}")], &format!("{RADIUS} mm - {n}_Wall"))
    })?;
    let cut = m.extrude("compartment", sketch, &format!("{top} - {FEET} mm - {n}_Floor"), 0, "cut")?;
    m.pattern("compartments", &[cut], ["Columns", "Rows"], [&format!("{x} + {n}_Wall"), &format!("{y} + {n}_Wall")])
}

/// The stacking lip: a block around the rim, opened up to the shape of a foot. Suppressing the
/// lip's timeline folder turns the bin into one that does not stack.
fn lip(m: &mut Maker, inside: Option<&Inside>, top: &str) -> Result<()> {
    let n = m.name.clone();
    let radius = |inset: f64| format!("{:.2} mm", RADIUS - inset);
    let inset = |inset: f64| format!("{GAP_NAME} + {inset} mm");
    let outer = format!("{RADIUS} mm");
    if inside.is_some_and(Inside::needs_support) {
        let z = format!("{top} - {} mm + {n}_Wall", LIP_BELOW + LIP);
        m.outline("lip block", &z, GAP_NAME, &outer, &format!("{} mm - {n}_Wall", LIP_BELOW + LIP + LIP_ABOVE), 0, "join")?;
        m.outline("lip slope below", &z, &format!("{GAP_NAME} + {n}_Wall"), &format!("{RADIUS} mm - {n}_Wall"), &format!("{LIP} mm - {n}_Wall"), -45, "cut")?;
        m.outline("lip opening", &format!("{top} - {LIP_BELOW} mm"), &inset(LIP), &radius(LIP), &format!("{LIP_BELOW} mm"), 0, "cut")?;
    } else {
        m.outline("lip block", top, GAP_NAME, &outer, &format!("{LIP_ABOVE} mm"), 0, "join")?;
    }
    m.outline("lip lower slope", top, &inset(LIP), &radius(LIP), "0.7 mm", 45, "cut")?;
    m.outline("lip straight", &format!("{top} + 0.7 mm"), &inset(1.9), &radius(1.9), "1.8 mm", 0, "cut")?;
    m.outline("lip upper slope", &format!("{top} + 2.5 mm"), &inset(1.9), &radius(1.9), "1.5 mm", 45, "cut")?;
    Ok(())
}

/// Grid columns to move the bin by, so it stands clear of what is in the design already.
fn free_column(bodies: &[&Value], bin: &Bin) -> i64 {
    let corner = |b: &Value, end: &str, axis: usize| b["bbox"][end][axis].as_f64();
    let (x, y) = (bin.length as f64 * PITCH, bin.width as f64 * PITCH);
    let in_the_way = bodies.iter().any(|b| {
        let (Some(x0), Some(x1), Some(y0), Some(y1)) = (corner(b, "min", 0), corner(b, "max", 0), corner(b, "min", 1), corner(b, "max", 1)) else { return false };
        x0 < x && x1 > 0.0 && y0 < y && y1 > 0.0
    });
    if !in_the_way {
        return 0;
    }
    let right = bodies.iter().filter_map(|b| corner(b, "max", 0)).fold(0.0, f64::max);
    (right / PITCH).ceil() as i64 + 1
}

fn rectangle(p0: [&str; 2], p1: [&str; 2], radius: &str) -> Result<()> {
    run("sketch.rectangle.rounded", json!({"p0": p0, "p1": p1, "radius": radius}))?;
    Ok(())
}

fn run(command: &str, args: Value) -> Result<Value> {
    let reply = commands::run(command, &args.to_string())?;
    serde_json::from_str(&reply).map_err(|e| failed(command, e.to_string()))
}

fn id_of(reply: &Value, key: &str, command: &str) -> Result<i64> {
    reply[key].as_i64().ok_or_else(|| failed(command, format!("its reply has no `{key}`")))
}

fn whole(p: &Value, key: &str, default: i64, least: i64, most: i64) -> Result<i64> {
    let value = if p[key].is_null() { Some(default) } else { p[key].as_i64() };
    value.filter(|v| (least..=most).contains(v)).ok_or_else(|| invalid(key, format!("must be a whole number from {least} to {most}")))
}

fn number(p: &Value, key: &str, default: f64, least: f64, most: f64) -> Result<f64> {
    let value = if p[key].is_null() { Some(default) } else { p[key].as_f64() };
    value.filter(|v| (least..=most).contains(v)).ok_or_else(|| invalid(key, format!("must be from {least} to {most} mm")))
}

fn invalid(field: &str, reason: String) -> PluginError {
    PluginError::InvalidInput(FieldFailure { field: field.into(), reason })
}

fn failed(command: &str, reason: String) -> PluginError {
    PluginError::CommandFailed(CommandFailure { command: command.into(), reason })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(entry: &str, values: Value) -> Value {
        let reply = <Plugin as DialogGuest>::update_fields(entry.into(), values.to_string());
        serde_json::from_str(&reply.expect("the hook answers")).expect("the reply is JSON")
    }

    #[test]
    fn total_height_follows_height_and_lip() {
        let hint = |values| reply("bin", values)["height"]["hint"].clone();
        assert_eq!(hint(json!({"height": 3, "stackable": true})), "Total height (25 mm, with the 4 mm lip)");
        assert_eq!(hint(json!({"height": 3, "stackable": false})), "Total height (21 mm)");
        assert_eq!(hint(json!({"height": 30})), "Total height (214 mm, with the 4 mm lip)");
    }

    #[test]
    fn no_hint_without_a_height() {
        assert_eq!(reply("bin", json!({"stackable": true})), json!({}));
        assert_eq!(reply("other", json!({"height": 3})), json!({}));
    }
}
