//! Minimal WAV reading and writing for `probe`, so real recordings can be
//! run through the DSP without a DAW. Reads PCM 16/24/32-bit and 32-bit
//! float; writes 32-bit float. No dependencies. Not for the audio thread.

use std::fs;
use std::io;
use std::path::Path;

pub struct Wav {
    pub sample_rate: u32,
    /// One Vec per channel.
    pub channels: Vec<Vec<f32>>,
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

pub fn read(path: &Path) -> io::Result<Wav> {
    let b = fs::read(path)?;
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(bad("not a RIFF/WAVE file"));
    }
    let (mut fmt, mut data) = (None, None);
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let size = u32_at(&b, i + 4) as usize;
        let body = i + 8;
        let end = (body + size).min(b.len());
        match id {
            b"fmt " => fmt = Some(&b[body..end]),
            b"data" => data = Some(&b[body..end]),
            _ => {}
        }
        i = body + size + (size & 1); // chunks are padded to even length
    }
    let fmt = fmt.ok_or_else(|| bad("no fmt chunk"))?;
    let data = data.ok_or_else(|| bad("no data chunk"))?;
    if fmt.len() < 16 {
        return Err(bad("short fmt chunk"));
    }
    let mut format = u16_at(fmt, 0);
    let num_ch = u16_at(fmt, 2) as usize;
    let sample_rate = u32_at(fmt, 4);
    let bits = u16_at(fmt, 14);
    if format == 0xFFFE && fmt.len() >= 26 {
        format = u16_at(fmt, 24); // WAVE_FORMAT_EXTENSIBLE: real format in the subtype GUID
    }
    if num_ch == 0 {
        return Err(bad("zero channels"));
    }
    let bytes = (bits / 8) as usize;
    let decode: fn(&[u8]) -> f32 = match (format, bits) {
        (1, 16) => |s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32_768.0,
        (1, 24) => |s| (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
        (1, 32) => |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
        (3, 32) => |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
        _ => {
            return Err(bad(&format!(
                "unsupported WAV format {format}, {bits} bits"
            )))
        }
    };
    let frames = data.len() / (bytes * num_ch);
    let mut channels = vec![Vec::with_capacity(frames); num_ch];
    for f in 0..frames {
        for (c, ch) in channels.iter_mut().enumerate() {
            let at = (f * num_ch + c) * bytes;
            ch.push(decode(&data[at..at + bytes]));
        }
    }
    Ok(Wav {
        sample_rate,
        channels,
    })
}

/// Write 32-bit float. All channels must have the same length.
pub fn write(path: &Path, sample_rate: u32, channels: &[Vec<f32>]) -> io::Result<()> {
    let num_ch = channels.len().max(1);
    let frames = channels.first().map_or(0, |c| c.len());
    let data_len = (frames * num_ch * 4) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    out.extend_from_slice(&(num_ch as u16).to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * num_ch as u32 * 4).to_le_bytes());
    out.extend_from_slice(&(num_ch as u16 * 4).to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for f in 0..frames {
        for ch in channels {
            out.extend_from_slice(&ch.get(f).copied().unwrap_or(0.0).to_le_bytes());
        }
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_then_read_round_trips() {
        let path = std::env::temp_dir().join(format!("wav_round_trip_{}.wav", std::process::id()));
        let l = vec![0.0, 0.25, -0.5, 1.0];
        let r = vec![0.1, -0.1, 0.2, -0.2];
        write(&path, 44_100, &[l.clone(), r.clone()]).unwrap();
        let w = read(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(w.sample_rate, 44_100);
        assert_eq!(w.channels, vec![l, r]);
    }
}
