use std::collections::HashMap;

use bevy::prelude::*;
use serde::Deserialize;

use crate::components::{MaterialKind, PieceRole};
use crate::destruction::Piece;

pub struct AssetsPlugin;

impl Plugin for AssetsPlugin {
    fn build(&self, _app: &mut App) {}
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedPiece {
    pub piece: Piece,
    pub translation: [f32; 3],
}

pub fn pieces_from_gltf(text: &str) -> Result<Vec<Piece>, String> {
    Ok(placed_pieces(text)?
        .into_iter()
        .map(|placed| placed.piece)
        .collect())
}

pub fn placed_pieces(text: &str) -> Result<Vec<PlacedPiece>, String> {
    let root = parse_json(text)?;
    let Some(nodes) = root.get("nodes") else {
        return Ok(Vec::new());
    };
    let Json::Array(nodes) = nodes else {
        return Err("gltf nodes is not an array".into());
    };
    let mut placed = Vec::new();
    for node in nodes {
        let Some(name) = node.get("name").and_then(Json::as_str) else {
            continue;
        };
        if !name.starts_with("piece_") {
            continue;
        }
        let Some(extras) = node.get("extras") else {
            return Err(format!("piece {name} is missing extras"));
        };
        let Some(tbs) = extras.get("tbs") else {
            return Err(format!("piece {name} is missing extras.tbs"));
        };
        placed.push(PlacedPiece {
            piece: piece_from_tbs(name, tbs)?,
            translation: translation_of(node, name)?,
        });
    }
    Ok(placed)
}

#[derive(Deserialize)]
struct FacilityRecord {
    health: f32,
    material: String,
    supports: Vec<String>,
    storey: i32,
    role: String,
}

pub fn pieces_from_facility_ron(text: &str) -> Result<Vec<Piece>, String> {
    let map: HashMap<String, FacilityRecord> =
        ron::from_str(text).map_err(|err| err.to_string())?;
    let mut pieces = Vec::new();
    for (name, record) in map {
        pieces.push(Piece {
            role: role_from_str(&record.role)?,
            material: material_from_str(&record.material)?,
            health: record.health,
            max_health: record.health,
            storey: record.storey,
            supports: record.supports,
            damaged: false,
            alive: record.health > 0.0,
            name,
        });
    }
    Ok(pieces)
}

fn piece_from_tbs(name: &str, tbs: &Json) -> Result<Piece, String> {
    let Json::Object(_) = tbs else {
        return Err(format!("piece {name} extras.tbs is not an object"));
    };
    let health = f32_field(tbs, "health", name)?;
    if !health.is_finite() || health < 0.0 {
        return Err(format!("piece {name} health is invalid"));
    }
    Ok(Piece {
        name: name.to_string(),
        role: role_from_str(&string_field(tbs, "role", name)?)?,
        material: material_from_str(&string_field(tbs, "material", name)?)?,
        health,
        max_health: health,
        storey: i32_field(tbs, "storey", name)?,
        supports: supports_field(tbs, name)?,
        damaged: false,
        alive: health > 0.0,
    })
}

fn translation_of(node: &Json, name: &str) -> Result<[f32; 3], String> {
    let Some(value) = node.get("translation") else {
        return Ok([0.0, 0.0, 0.0]);
    };
    let Json::Array(items) = value else {
        return Err(format!("piece {name} translation is not an array"));
    };
    if items.len() != 3 {
        return Err(format!("piece {name} translation must have 3 components"));
    }
    let mut translation = [0.0; 3];
    for (index, item) in items.iter().enumerate() {
        let Json::Number(component) = item else {
            return Err(format!(
                "piece {name} translation component is not a number"
            ));
        };
        translation[index] = *component as f32;
    }
    Ok(translation)
}

fn f32_field(tbs: &Json, key: &str, name: &str) -> Result<f32, String> {
    match required(tbs, key, name)? {
        Json::Number(value) => Ok(*value as f32),
        _ => Err(format!("piece {name} field {key} is not a number")),
    }
}

fn i32_field(tbs: &Json, key: &str, name: &str) -> Result<i32, String> {
    match required(tbs, key, name)? {
        Json::Number(value) => {
            if !value.is_finite() {
                return Err(format!("piece {name} field {key} is invalid"));
            }
            let storey = *value as i32;
            if (storey as f64 - *value).abs() > 1e-6 {
                return Err(format!("piece {name} field {key} is not an integer"));
            }
            Ok(storey)
        }
        _ => Err(format!("piece {name} field {key} is not a number")),
    }
}

fn string_field(tbs: &Json, key: &str, name: &str) -> Result<String, String> {
    match required(tbs, key, name)? {
        Json::String(value) => Ok(value.clone()),
        _ => Err(format!("piece {name} field {key} is not a string")),
    }
}

fn supports_field(tbs: &Json, name: &str) -> Result<Vec<String>, String> {
    match required(tbs, "supports", name)? {
        Json::Array(items) => {
            let mut supports = Vec::new();
            for item in items {
                match item {
                    Json::String(support) => supports.push(support.clone()),
                    _ => return Err(format!("piece {name} support is not a string")),
                }
            }
            Ok(supports)
        }
        _ => Err(format!("piece {name} supports is not an array")),
    }
}

fn required<'a>(tbs: &'a Json, key: &str, name: &str) -> Result<&'a Json, String> {
    tbs.get(key)
        .ok_or_else(|| format!("piece {name} extras.tbs is missing {key}"))
}

fn role_from_str(text: &str) -> Result<PieceRole, String> {
    match text.to_ascii_lowercase().as_str() {
        "wall" => Ok(PieceRole::Wall),
        "floor" => Ok(PieceRole::Floor),
        "window" => Ok(PieceRole::Window),
        "beam" => Ok(PieceRole::Beam),
        "roof" => Ok(PieceRole::Roof),
        "door" => Ok(PieceRole::Door),
        "prop" => Ok(PieceRole::Prop),
        other => Err(format!("unknown piece role {other}")),
    }
}

fn material_from_str(text: &str) -> Result<MaterialKind, String> {
    match text.to_ascii_lowercase().as_str() {
        "concrete" => Ok(MaterialKind::Concrete),
        "glass" => Ok(MaterialKind::Glass),
        "metal" => Ok(MaterialKind::Metal),
        "composite" => Ok(MaterialKind::Composite),
        other => Err(format!("unknown material {other}")),
    }
}

#[derive(Clone, Debug)]
enum Json {
    Null,
    True,
    False,
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.iter().find(|(name, _)| name == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(value) => Some(value),
            _ => None,
        }
    }

    #[cfg(test)]
    fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    #[cfg(test)]
    fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(value) => Some(*value),
            _ => None,
        }
    }
}

struct Parser<'a> {
    src: &'a str,
    i: usize,
}

impl<'a> Parser<'a> {
    fn err(&self, message: &str) -> String {
        format!("{message} at byte {}", self.i)
    }

    fn peek(&self) -> Option<char> {
        self.src[self.i..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += c.len_utf8();
        Some(c)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\n' | '\r' | '\t')) {
            self.bump();
        }
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some('n') => self.literal("null", Json::Null),
            Some('t') => self.literal("true", Json::True),
            Some('f') => self.literal("false", Json::False),
            Some('"') => Ok(Json::String(self.parse_string()?)),
            Some('[') => self.parse_array(),
            Some('{') => self.parse_object(),
            Some('-') | Some('0'..='9') => self.parse_number(),
            _ => Err(self.err("expected value")),
        }
    }

    fn literal(&mut self, literal: &str, value: Json) -> Result<Json, String> {
        if self.src[self.i..].starts_with(literal) {
            self.i += literal.len();
            Ok(value)
        } else {
            Err(self.err("expected value"))
        }
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.bump();
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(']') {
            self.bump();
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.bump() {
                Some(',') => self.skip_ws(),
                Some(']') => return Ok(Json::Array(items)),
                _ => return Err(self.err("expected ',' or ']'")),
            }
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.bump();
        self.skip_ws();
        let mut fields = Vec::new();
        if self.peek() == Some('}') {
            self.bump();
            return Ok(Json::Object(fields));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') {
                return Err(self.err("expected object key"));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.bump() != Some(':') {
                return Err(self.err("expected ':'"));
            }
            let value = self.parse_value()?;
            fields.push((key, value));
            self.skip_ws();
            match self.bump() {
                Some(',') => {}
                Some('}') => return Ok(Json::Object(fields)),
                _ => return Err(self.err("expected ',' or '}'")),
            }
        }
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.i;
        if self.peek() == Some('-') {
            self.bump();
        }
        match self.peek() {
            Some('0') => {
                self.bump();
            }
            Some('1'..='9') => {
                while matches!(self.peek(), Some('0'..='9')) {
                    self.bump();
                }
            }
            _ => return Err(self.err("expected number")),
        }
        if self.peek() == Some('.') {
            self.bump();
            if !matches!(self.peek(), Some('0'..='9')) {
                return Err(self.err("expected digit after decimal"));
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.bump();
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.bump();
            if matches!(self.peek(), Some('+' | '-')) {
                self.bump();
            }
            if !matches!(self.peek(), Some('0'..='9')) {
                return Err(self.err("expected exponent"));
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.bump();
            }
        }
        let text = &self.src[start..self.i];
        match text.parse::<f64>() {
            Ok(value) => Ok(Json::Number(value)),
            Err(_) => Err(format!("invalid number {text}")),
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.bump() != Some('"') {
            return Err(self.err("expected string"));
        }
        let mut out = String::new();
        loop {
            let Some(c) = self.bump() else {
                return Err(self.err("unterminated string"));
            };
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let Some(escaped) = self.bump() else {
                        return Err(self.err("unterminated escape"));
                    };
                    match escaped {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => out.push(self.unicode_escape()?),
                        _ => return Err(self.err("invalid escape")),
                    }
                }
                other if (other as u32) < 0x20 => return Err(self.err("raw control in string")),
                other => out.push(other),
            }
        }
    }

    fn unicode_escape(&mut self) -> Result<char, String> {
        let mut hex = String::new();
        for _ in 0..4 {
            let Some(c) = self.bump() else {
                return Err(self.err("short unicode escape"));
            };
            hex.push(c);
        }
        let code = u32::from_str_radix(&hex, 16).map_err(|_| self.err("bad unicode escape"))?;
        char::from_u32(code).ok_or_else(|| self.err("invalid unicode scalar"))
    }
}

fn parse_json(text: &str) -> Result<Json, String> {
    let mut parser = Parser { src: text, i: 0 };
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.i != parser.src.len() {
        return Err(parser.err("trailing data"));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FACILITY_GLTF: &str = include_str!("../assets/models/facility.gltf");

    #[test]
    fn pieces_from_gltf_returns_facility_names() {
        let pieces = pieces_from_gltf(FACILITY_GLTF).unwrap();
        let names: Vec<&str> = pieces.iter().map(|piece| piece.name.as_str()).collect();
        for name in [
            "piece_bank_wall_0",
            "piece_bank_floor_0",
            "piece_bank_window_0",
            "piece_bank_beam_0",
            "piece_bank_roof_0",
            "piece_bank_door_0",
        ] {
            assert!(names.contains(&name), "missing {name}");
        }

        let wall = find(&pieces, "piece_bank_wall_0");
        assert_eq!(wall.role, PieceRole::Wall);
        assert_eq!(wall.material, MaterialKind::Concrete);
        assert_eq!(wall.storey, 0);
        assert_eq!(wall.supports, vec!["piece_bank_beam_0".to_string()]);
        assert_eq!(wall.health, 100.0);
        assert!(wall.alive && !wall.damaged);

        let floor = find(&pieces, "piece_bank_floor_0");
        assert_eq!(floor.role, PieceRole::Floor);
        assert_eq!(floor.supports, vec!["piece_bank_wall_0".to_string()]);

        let window = find(&pieces, "piece_bank_window_0");
        assert_eq!(window.role, PieceRole::Window);
        assert_eq!(window.material, MaterialKind::Glass);
        assert!(window.supports.is_empty());

        let beam = find(&pieces, "piece_bank_beam_0");
        assert_eq!(beam.role, PieceRole::Beam);
        assert_eq!(beam.material, MaterialKind::Metal);
        assert!(beam.supports.is_empty());

        let roof = find(&pieces, "piece_bank_roof_0");
        assert_eq!(roof.role, PieceRole::Roof);
        assert_eq!(roof.storey, 1);
        assert_eq!(roof.supports, vec!["piece_bank_wall_1".to_string()]);

        let upper = find(&pieces, "piece_bank_wall_1");
        assert_eq!(upper.role, PieceRole::Wall);
        assert_eq!(upper.storey, 1);
        assert_eq!(upper.supports, vec!["piece_bank_beam_0".to_string()]);

        let door = find(&pieces, "piece_bank_door_0");
        assert_eq!(door.role, PieceRole::Door);
        assert_eq!(door.material, MaterialKind::Metal);
        assert_eq!(door.storey, 0);
        assert!(door.supports.is_empty());
    }

    #[test]
    fn facility_ron_repeats_gltf_pieces() {
        let gltf = pieces_from_gltf(FACILITY_GLTF).unwrap();
        let ron_pieces =
            pieces_from_facility_ron(include_str!("../assets/data/buildings/facility.ron"))
                .unwrap();
        assert_eq!(gltf.len(), ron_pieces.len());
        for piece in &gltf {
            let sidecar = ron_pieces
                .iter()
                .find(|other| other.name == piece.name)
                .unwrap_or_else(|| panic!("missing sidecar {}", piece.name));
            assert_eq!(sidecar, piece);
        }
    }

    #[test]
    fn facility_translations_fit_a_twelve_metre_box() {
        let placed = placed_pieces(FACILITY_GLTF).unwrap();
        assert!(!placed.is_empty());
        for item in &placed {
            let [x, y, z] = item.translation;
            assert!((-6.0..=6.0).contains(&x), "{x}");
            assert!((0.0..=6.0).contains(&y), "{y}");
            assert!((-6.0..=6.0).contains(&z), "{z}");
        }
    }

    #[test]
    fn embedded_buffer_matches_byte_length() {
        let root = parse_json(FACILITY_GLTF).unwrap();
        let buffers = root.get("buffers").and_then(Json::as_array).unwrap();
        let buffer = &buffers[0];
        let byte_length = buffer.get("byteLength").and_then(Json::as_f64).unwrap() as usize;
        let uri = buffer.get("uri").and_then(Json::as_str).unwrap();
        let prefix = "data:application/octet-stream;base64,";
        assert!(uri.starts_with(prefix));
        let bytes = decode_base64(&uri[prefix.len()..]).unwrap();
        assert_eq!(bytes.len(), byte_length);
    }

    #[test]
    fn piece_missing_extras_is_an_error() {
        let text = r#"{"nodes":[{"name":"piece_bank_wall_0"}]}"#;
        let err = pieces_from_gltf(text).unwrap_err();
        assert!(err.contains("extras"), "{err}");
    }

    fn find<'a>(pieces: &'a [Piece], name: &str) -> &'a Piece {
        pieces
            .iter()
            .find(|piece| piece.name == name)
            .unwrap_or_else(|| panic!("missing {name}"))
    }

    fn decode_base64(text: &str) -> Result<Vec<u8>, String> {
        fn val(c: u8) -> Result<u32, String> {
            match c {
                b'A'..=b'Z' => Ok((c - b'A') as u32),
                b'a'..=b'z' => Ok((c - b'a') as u32 + 26),
                b'0'..=b'9' => Ok((c - b'0') as u32 + 52),
                b'+' => Ok(62),
                b'/' => Ok(63),
                _ => Err("bad base64".into()),
            }
        }
        let bytes = text.as_bytes();
        if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
            return Err("bad base64 length".into());
        }
        let mut out = Vec::new();
        for chunk in bytes.chunks(4) {
            let (a, b, c, d) = (chunk[0], chunk[1], chunk[2], chunk[3]);
            let av = val(a)?;
            let bv = val(b)?;
            out.push(((av << 2) | (bv >> 4)) as u8);
            if c != b'=' {
                let cv = val(c)?;
                out.push(((bv << 4) | (cv >> 2)) as u8);
                if d != b'=' {
                    let dv = val(d)?;
                    out.push(((cv << 6) | dv) as u8);
                }
            }
        }
        Ok(out)
    }
}
