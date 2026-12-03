//! JSON for the browser: answers cross the WASM boundary as one string, written with
//! serde_json and parsed with `JSON.parse` on the TypeScript side. The result types
//! derive `Serialize`; their floats go through [`num`] so the numbers stay short.

use serde::{Serialize, Serializer};

/// Compact JSON text for an answer.
pub fn to_string<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).expect("answers are plain structs and lists with string keys, which always serialize")
}

/// A float rounded to 6 significant digits; whole numbers are written without a
/// fraction (`2`, not `2.0`), and NaN or infinity as `null`. Use with
/// `#[serde(serialize_with = "json::num")]`.
pub fn num<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    let f = *v;
    if !f.is_finite() {
        s.serialize_none()
    } else if f.fract() == 0.0 && f.abs() < 1e15 {
        // Whole and well inside i64's range, so the cast is exact.
        s.serialize_i64(f as i64)
    } else {
        // Parse the rounded text back to drop the digits past the sixth.
        s.serialize_f64(format!("{f:.5e}").parse().unwrap_or(f))
    }
}

/// [`num`] for an optional float (`None` is `null`).
pub fn opt_num<S: Serializer>(v: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some(f) => num(f, s),
        None => s.serialize_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize)]
    struct Sample {
        word: &'static str,
        n: u32,
        #[serde(serialize_with = "num")]
        rate: f64,
        #[serde(serialize_with = "num")]
        whole: f64,
        #[serde(serialize_with = "num")]
        nan: f64,
        list: (bool, Option<u8>),
        #[serde(serialize_with = "opt_num")]
        maybe: Option<f64>,
    }

    #[test]
    fn writes_compact_json_with_short_numbers() {
        let j = Sample {
            word: "o'er \"quoted\"\n",
            n: 3,
            rate: 1.0 / 3.0,
            whole: 2.0,
            nan: f64::NAN,
            list: (true, None),
            maybe: Some(0.25),
        };
        assert_eq!(
            to_string(&j),
            r#"{"word":"o'er \"quoted\"\n","n":3,"rate":0.333333,"whole":2,"nan":null,"list":[true,null],"maybe":0.25}"#
        );
    }
}
