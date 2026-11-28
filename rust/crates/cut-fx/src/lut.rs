use thiserror::Error;

/// Adobe `.cube` 1D or 3D LUT with tetrahedral interpolation for 3D tables.
#[derive(Debug, Clone, PartialEq)]
pub struct CubeLut {
    pub title: Option<String>,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    pub kind: CubeLutKind,
    /// Table RGB entries. For 3D LUT of size N: length == N^3, indexed by `r + N * (g + N * b)`
    /// (standard Adobe `.cube` spec: red changes fastest, blue changes slowest).
    pub data: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CubeLutKind {
    Lut1D { size: usize },
    Lut3D { size: usize },
}

#[derive(Debug, Error)]
pub enum LutError {
    #[error("Missing LUT_1D_SIZE or LUT_3D_SIZE header in .cube file")]
    MissingSize,
    #[error("Invalid LUT size '{0}' (must be >= 2)")]
    InvalidSize(usize),
    #[error("Malformed .cube line {line}: {message}")]
    ParseError { line: usize, message: String },
    #[error("Entry count mismatch: expected {expected}, found {actual}")]
    EntryCountMismatch { expected: usize, actual: usize },
}

impl CubeLut {
    /// Creates an exact identity 1D LUT of `size` entries.
    pub fn identity_1d(size: usize) -> Self {
        let n = size.max(2);
        let mut data = Vec::with_capacity(n);
        for i in 0..n {
            let v = i as f32 / (n - 1) as f32;
            data.push([v, v, v]);
        }
        Self {
            title: Some("Identity 1D".into()),
            domain_min: [0.0, 0.0, 0.0],
            domain_max: [1.0, 1.0, 1.0],
            kind: CubeLutKind::Lut1D { size: n },
            data,
        }
    }

    /// Creates an exact identity 3D LUT of `size x size x size` entries.
    pub fn identity_3d(size: usize) -> Self {
        let n = size.max(2);
        let mut data = Vec::with_capacity(n * n * n);
        let denom = (n - 1) as f32;
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    data.push([r as f32 / denom, g as f32 / denom, b as f32 / denom]);
                }
            }
        }
        Self {
            title: Some("Identity 3D".into()),
            domain_min: [0.0, 0.0, 0.0],
            domain_max: [1.0, 1.0, 1.0],
            kind: CubeLutKind::Lut3D { size: n },
            data,
        }
    }

    /// Parses an Adobe `.cube` 1D or 3D LUT file.
    pub fn parse(text: &str) -> Result<Self, LutError> {
        let mut title = None;
        let mut domain_min = [0.0f32; 3];
        let mut domain_max = [1.0f32; 3];
        let mut kind: Option<CubeLutKind> = None;
        let mut data = Vec::new();

        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("TITLE") {
                let t = rest.trim().trim_matches('"').to_string();
                if !t.is_empty() {
                    title = Some(t);
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("LUT_1D_SIZE") {
                let size: usize = rest.trim().parse().map_err(|_| LutError::ParseError {
                    line: line_no,
                    message: "Invalid LUT_1D_SIZE integer".into(),
                })?;
                if size < 2 {
                    return Err(LutError::InvalidSize(size));
                }
                kind = Some(CubeLutKind::Lut1D { size });
                continue;
            }
            if let Some(rest) = line.strip_prefix("LUT_3D_SIZE") {
                let size: usize = rest.trim().parse().map_err(|_| LutError::ParseError {
                    line: line_no,
                    message: "Invalid LUT_3D_SIZE integer".into(),
                })?;
                if size < 2 {
                    return Err(LutError::InvalidSize(size));
                }
                kind = Some(CubeLutKind::Lut3D { size });
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MIN") {
                domain_min = parse_triple(rest, line_no)?;
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MAX") {
                domain_max = parse_triple(rest, line_no)?;
                continue;
            }
            // Skip optional legacy 1D/3D input range keywords if present
            if line.starts_with("LUT_1D_INPUT_RANGE") || line.starts_with("LUT_3D_INPUT_RANGE") {
                continue;
            }
            data.push(parse_triple(line, line_no)?);
        }

        let kind = kind.ok_or(LutError::MissingSize)?;
        let expected = match kind {
            CubeLutKind::Lut1D { size } => size,
            CubeLutKind::Lut3D { size } => size * size * size,
        };
        if data.len() != expected {
            return Err(LutError::EntryCountMismatch {
                expected,
                actual: data.len(),
            });
        }

        Ok(Self {
            title,
            domain_min,
            domain_max,
            kind,
            data,
        })
    }

    /// Exports this LUT back to Adobe `.cube` text format.
    pub fn to_cube_string(&self) -> String {
        let mut out = String::new();
        if let Some(ref title) = self.title {
            out.push_str(&format!("TITLE \"{title}\"\n"));
        }
        out.push_str(&format!(
            "DOMAIN_MIN {:.6} {:.6} {:.6}\n",
            self.domain_min[0], self.domain_min[1], self.domain_min[2]
        ));
        out.push_str(&format!(
            "DOMAIN_MAX {:.6} {:.6} {:.6}\n",
            self.domain_max[0], self.domain_max[1], self.domain_max[2]
        ));
        match self.kind {
            CubeLutKind::Lut1D { size } => out.push_str(&format!("LUT_1D_SIZE {size}\n")),
            CubeLutKind::Lut3D { size } => out.push_str(&format!("LUT_3D_SIZE {size}\n")),
        }
        for px in &self.data {
            out.push_str(&format!("{:.6} {:.6} {:.6}\n", px[0], px[1], px[2]));
        }
        out
    }

    /// Samples this LUT at `rgb`, using exact 6-tetrahedra tetrahedral interpolation for 3D LUTs
    /// and linear interpolation for 1D LUTs.
    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let norm = [
            normalize_domain(rgb[0], self.domain_min[0], self.domain_max[0]),
            normalize_domain(rgb[1], self.domain_min[1], self.domain_max[1]),
            normalize_domain(rgb[2], self.domain_min[2], self.domain_max[2]),
        ];

        match self.kind {
            CubeLutKind::Lut1D { size } => {
                let last = (size - 1) as f32;
                let mut out = [0.0f32; 3];
                for ch in 0..3 {
                    let pos = norm[ch] * last;
                    let i0 = (pos.floor() as usize).min(size - 1);
                    let i1 = (i0 + 1).min(size - 1);
                    let t = pos - i0 as f32;
                    out[ch] = self.data[i0][ch] * (1.0 - t) + self.data[i1][ch] * t;
                }
                out
            }
            CubeLutKind::Lut3D { size } => self.sample_3d_tetrahedral(size, norm),
        }
    }

    fn sample_3d_tetrahedral(&self, size: usize, norm: [f32; 3]) -> [f32; 3] {
        let last = (size - 1) as f32;
        let rx = norm[0] * last;
        let gy = norm[1] * last;
        let bz = norm[2] * last;

        let r0 = (rx.floor() as usize).min(size - 1);
        let g0 = (gy.floor() as usize).min(size - 1);
        let b0 = (bz.floor() as usize).min(size - 1);
        let r1 = (r0 + 1).min(size - 1);
        let g1 = (g0 + 1).min(size - 1);
        let b1 = (b0 + 1).min(size - 1);

        let dr = rx - r0 as f32;
        let dg = gy - g0 as f32;
        let db = bz - b0 as f32;

        let at =
            |r: usize, g: usize, b: usize| -> [f32; 3] { self.data[r + size * (g + size * b)] };

        let c000 = at(r0, g0, b0);
        let c111 = at(r1, g1, b1);

        // Exact 6-tetrahedra decomposition of the unit cube [0,1]^3.
        let (c_a, c_b, w_a, w_b, w_c) = if dr >= dg {
            if dg >= db {
                // T1: dr >= dg >= db
                (at(r1, g0, b0), at(r1, g1, b0), dr, dg, db)
            } else if dr >= db {
                // T2: dr >= db > dg
                (at(r1, g0, b0), at(r1, g0, b1), dr, db, dg)
            } else {
                // T3: db > dr >= dg
                (at(r0, g0, b1), at(r1, g0, b1), db, dr, dg)
            }
        } else if db > dg {
            // T4: db > dg > dr
            (at(r0, g0, b1), at(r0, g1, b1), db, dg, dr)
        } else if db > dr {
            // T5: dg >= db > dr
            (at(r0, g1, b0), at(r0, g1, b1), dg, db, dr)
        } else {
            // T6: dg > dr >= db
            (at(r0, g1, b0), at(r1, g1, b0), dg, dr, db)
        };

        let mut out = [0.0f32; 3];
        for i in 0..3 {
            out[i] = c000[i]
                + (c_a[i] - c000[i]) * w_a
                + (c_b[i] - c_a[i]) * w_b
                + (c111[i] - c_b[i]) * w_c;
        }
        out
    }
}

fn normalize_domain(v: f32, lo: f32, hi: f32) -> f32 {
    let span = hi - lo;
    if span.abs() < 1e-6 {
        0.0
    } else {
        ((v - lo) / span).clamp(0.0, 1.0)
    }
}

fn parse_triple(s: &str, line: usize) -> Result<[f32; 3], LutError> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 3 {
        return Err(LutError::ParseError {
            line,
            message: format!("Expected 3 float values, found {}", parts.len()),
        });
    }
    let mut vals = [0.0f32; 3];
    for (i, p) in parts.iter().enumerate() {
        let v: f32 = p.parse().map_err(|_| LutError::ParseError {
            line,
            message: format!("Invalid float '{p}'"),
        })?;
        if !v.is_finite() {
            return Err(LutError::ParseError {
                line,
                message: "Non-finite float in LUT".into(),
            });
        }
        vals[i] = v;
    }
    Ok(vals)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_lut_3d_identity_tetrahedral_preserves_colors() {
        let id3 = CubeLut::identity_3d(17);
        let samples = [
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.23, 0.61, 0.89],
            [0.77, 0.12, 0.44],
            [0.5, 0.5, 0.5],
        ];
        for rgb in samples {
            let out = id3.sample(rgb);
            for ch in 0..3 {
                assert!(
                    (out[ch] - rgb[ch]).abs() < 1e-5,
                    "Identity 3D LUT mismatch for {rgb:?}: got {out:?}"
                );
            }
        }
    }

    #[test]
    fn cube_lut_1d_and_3d_export_parse_roundtrip() {
        let id3 = CubeLut::identity_3d(17);
        let parsed_3d = CubeLut::parse(&id3.to_cube_string()).expect("3D .cube should re-parse");
        assert_eq!(parsed_3d.kind, CubeLutKind::Lut3D { size: 17 });
        assert_eq!(parsed_3d.data.len(), 17 * 17 * 17);
        for (a, b) in id3.data.iter().zip(parsed_3d.data.iter()) {
            for ch in 0..3 {
                assert!((a[ch] - b[ch]).abs() < 1e-5);
            }
        }

        let id1 = CubeLut::identity_1d(65);
        let parsed_1d = CubeLut::parse(&id1.to_cube_string()).expect("1D .cube should re-parse");
        assert_eq!(parsed_1d.kind, CubeLutKind::Lut1D { size: 65 });
        let out1 = parsed_1d.sample([0.33, 0.66, 0.91]);
        assert!((out1[0] - 0.33).abs() < 1e-4);
        assert!((out1[1] - 0.66).abs() < 1e-4);
        assert!((out1[2] - 0.91).abs() < 1e-4);
    }

    #[test]
    fn cube_lut_malformed_files_return_structured_errors() {
        assert!(matches!(
            CubeLut::parse("TITLE \"No Size\"\n0.0 0.0 0.0\n"),
            Err(LutError::MissingSize)
        ));
        assert!(matches!(
            CubeLut::parse("LUT_3D_SIZE 1\n0.0 0.0 0.0\n"),
            Err(LutError::InvalidSize(1))
        ));
        assert!(matches!(
            CubeLut::parse("LUT_1D_SIZE 2\n0.0 0.0\n1.0 1.0 1.0\n"),
            Err(LutError::ParseError { line: 2, .. })
        ));
        assert!(matches!(
            CubeLut::parse("LUT_1D_SIZE 2\n0.0 NaN 0.0\n1.0 1.0 1.0\n"),
            Err(LutError::ParseError { line: 2, .. })
        ));
        assert!(matches!(
            CubeLut::parse("LUT_1D_SIZE 3\n0.0 0.0 0.0\n1.0 1.0 1.0\n"),
            Err(LutError::EntryCountMismatch {
                expected: 3,
                actual: 2
            })
        ));
    }
}
