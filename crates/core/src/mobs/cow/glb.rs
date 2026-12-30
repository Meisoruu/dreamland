//! Чтение GLB (glTF 2.0) — ровно то, что нужно моделям игры. Чего загрузчик не умеет, о том говорит ошибкой, а не
//! подставляет похожее.

use serde_json::Value;

/// Как число ведёт себя между ключами
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Interpolation {
    Linear,
    /// Держит прошлый ключ до следующего
    Step,
}

pub struct Glb<'a> {
    pub doc: Value,
    data: &'a [u8],
}

/// Одна дорожка клипа: какую кость и что в ней двигает
pub struct Channel {
    pub node: usize,
    pub path: String,
    pub how: Interpolation,
    pub times: Vec<f32>,
    pub values: Vec<f32>,
}

/// Номер из JSON
pub fn index(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

impl<'a> Glb<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Self, String> {
        let word = |at: usize| raw.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        if raw.get(..4) != Some(b"glTF") || word(4) != Some(2) {
            return Err("это не GLB второй версии".into());
        }
        if word(8) != Some(raw.len()) {
            return Err("файл обрезан".into());
        }
        let (mut at, mut doc, mut data) = (12, None, &raw[..0]);
        while let (Some(size), Some(kind)) = (word(at), raw.get(at + 4..at + 8)) {
            let body = raw.get(at + 8..at + 8 + size).ok_or("файл обрезан")?;
            match kind {
                b"JSON" => doc = Some(serde_json::from_slice(body).map_err(|e| format!("описание не читается: {e}"))?),
                b"BIN\0" => data = body,
                _ => {} // незнакомые куски по правилам формата пропускают
            }
            at += 8 + size;
        }
        Ok(Self { doc: doc.ok_or("нет описания")?, data })
    }

    pub fn view(&self, n: usize) -> Result<&'a [u8], String> {
        let v = &self.doc["bufferViews"][n];
        let (from, size) = (index(&v["byteOffset"]).unwrap_or(0), index(&v["byteLength"]));
        let part = size.and_then(|s| self.data.get(from..from.checked_add(s)?));
        part.ok_or_else(|| format!("кусок данных {n} вне файла"))
    }

    /// Числа списка: сколько их в одной записи, каким типом записаны, сами байты без пропусков
    fn raw(&self, n: Option<usize>, what: &str, wide: usize) -> Result<(usize, Vec<&'a [u8]>), String> {
        let n = n.ok_or_else(|| format!("{what}: нет данных"))?;
        let a = &self.doc["accessors"][n];
        if !a["sparse"].is_null() || a["normalized"] == true {
            return Err(format!("{what}: такая запись чисел не поддерживается"));
        }
        let kind = index(&a["componentType"]).unwrap_or(0);
        let size = match kind {
            5121 => 1,
            5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(format!("{what}: незнакомый тип чисел {kind}")),
        };
        let have = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            Some("MAT4") => 16,
            _ => 0,
        };
        if have != wide {
            return Err(format!("{what}: чисел в записи {have}, а нужно {wide}"));
        }
        let (count, view) = (index(&a["count"]).unwrap_or(0), index(&a["bufferView"]).ok_or(format!("{what}: нет данных"))?);
        let step = index(&self.doc["bufferViews"][view]["byteStride"]).unwrap_or(size * wide);
        let (data, from) = (self.view(view)?, index(&a["byteOffset"]).unwrap_or(0));
        let rows = (0..count).map(|i| data.get(from + i * step..from + i * step + size * wide));
        let rows = rows.collect::<Option<Vec<_>>>().ok_or_else(|| format!("{what}: данные вне файла"))?;
        Ok((kind, rows))
    }

    pub fn floats(&self, n: Option<usize>, what: &str, wide: usize) -> Result<Vec<f32>, String> {
        let (kind, rows) = self.raw(n, what, wide)?;
        if kind != 5126 {
            return Err(format!("{what}: нужны дробные числа"));
        }
        let all: Vec<f32> = rows.iter().flat_map(|r| r.as_chunks::<4>().0).map(|&b| f32::from_le_bytes(b)).collect();
        if all.iter().all(|v| v.is_finite()) { Ok(all) } else { Err(format!("{what}: бесконечные числа")) }
    }

    pub fn whole(&self, n: Option<usize>, what: &str, wide: usize) -> Result<Vec<u32>, String> {
        let (kind, rows) = self.raw(n, what, wide)?;
        let size = match kind {
            5121 => 1,
            5123 => 2,
            5125 => 4,
            _ => return Err(format!("{what}: нужны целые числа")),
        };
        let number = |b: &[u8]| b.iter().rev().fold(0, |v, &b| v << 8 | u32::from(b));
        Ok(rows.iter().flat_map(|r| r.chunks_exact(size)).map(number).collect())
    }

    /// Дорожки клипа
    pub fn channels(&self, clip: &Value) -> Result<Vec<Channel>, String> {
        let name = clip["name"].as_str().unwrap_or("без имени");
        list(&clip["channels"])
            .iter()
            .map(|c| {
                let path = c["target"]["path"].as_str().unwrap_or_default().to_owned();
                let node = index(&c["target"]["node"]).ok_or_else(|| format!("{name}: дорожка без кости"))?;
                let what = format!("{name}, {} {path}", self.doc["nodes"][node]["name"].as_str().unwrap_or("?"));
                let s = index(&c["sampler"]).map_or(&Value::Null, |n| &clip["samplers"][n]);
                let how = match s["interpolation"].as_str() {
                    None | Some("LINEAR") => Interpolation::Linear,
                    Some("STEP") => Interpolation::Step,
                    Some(other) => return Err(format!("{what}: переход {other} не поддерживается")),
                };
                let wide = match path.as_str() {
                    "translation" | "scale" => 3,
                    "rotation" => 4,
                    _ => return Err(format!("{what}: такие дорожки не поддерживаются")),
                };
                let times = self.floats(index(&s["input"]), &what, 1)?;
                let values = self.floats(index(&s["output"]), &what, wide)?;
                if times.is_empty() || values.len() != times.len() * wide || !times.is_sorted_by(|a, b| a < b) || times[0] < 0.0 {
                    return Err(format!("{what}: ключи не по порядку"));
                }
                Ok(Channel { node, path, how, times, values })
            })
            .collect()
    }
}
