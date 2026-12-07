//! hevc_vaapi in the bundled FFmpeg 7.1 on radeonsi codes a 1080-line frame as 1088 lines and leaves
//! the SPS conformance window off, so a decoder outputs 1920x1088 and a client sized to the display
//! renders nothing. FFmpeg 8 sets the window; until the bundled one does, set it here.

/// Sets the SPS conformance window of every SPS in an Annex-B `packet` so it decodes to
/// `width`x`height`. Leaves an SPS alone when it already has a window, codes no larger picture, or
/// cannot be parsed. Returns whether anything changed.
pub fn set_conformance_window(packet: &mut Vec<u8>, width: u32, height: u32) -> bool {
    let mut changed = false;
    let mut out = Vec::with_capacity(packet.len() + 8);
    let mut last = 0;
    for (start, end) in nal_units(packet) {
        let nal = &packet[start..end];
        if nal.len() > 2 && (nal[0] >> 1) & 0x3f == 33 {
            if let Some(rbsp) = patch_sps_rbsp(&unescape(&nal[2..]), width, height) {
                out.extend_from_slice(&packet[last..start]);
                out.extend_from_slice(&nal[..2]);
                out.extend_from_slice(&escape(&rbsp));
                last = end;
                changed = true;
            }
        }
    }
    if changed {
        out.extend_from_slice(&packet[last..]);
        *packet = out;
    }
    changed
}

/// (start, end) of each NAL unit payload, start codes excluded.
fn nal_units(data: &[u8]) -> Vec<(usize, usize)> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut units = Vec::new();
    for (k, &(_, payload)) in starts.iter().enumerate() {
        let mut end = starts.get(k + 1).map_or(data.len(), |&(code, _)| code);
        // A 4-byte start code leaves its leading zero on the previous unit.
        while end > payload && data[end - 1] == 0 && k + 1 < starts.len() {
            end -= 1;
        }
        units.push((payload, end));
    }
    units
}

fn unescape(ebsp: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(ebsp.len());
    let mut zeros = 0;
    for &b in ebsp {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if b == 0 { zeros + 1 } else { 0 };
        out.push(b);
    }
    out
}

fn escape(rbsp: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rbsp.len() + 4);
    let mut zeros = 0;
    for &b in rbsp {
        if zeros >= 2 && b <= 3 {
            out.push(3);
            zeros = 0;
        }
        zeros = if b == 0 { zeros + 1 } else { 0 };
        out.push(b);
    }
    out
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn bit(&mut self) -> Option<u32> {
        let byte = *self.data.get(self.pos / 8)?;
        let bit = (byte >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Some(bit as u32)
    }

    fn bits(&mut self, n: usize) -> Option<u32> {
        (0..n).try_fold(0, |v, _| Some(v << 1 | self.bit()?))
    }

    fn skip(&mut self, n: usize) -> Option<()> {
        (self.pos + n <= self.data.len() * 8).then(|| self.pos += n)
    }

    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1u32 << zeros) - 1 + self.bits(zeros)?)
    }
}

#[derive(Default)]
struct Writer {
    data: Vec<u8>,
    len: usize,
}

impl Writer {
    fn bit(&mut self, b: u32) {
        if self.len % 8 == 0 {
            self.data.push(0);
        }
        if let (1, Some(last)) = (b, self.data.last_mut()) {
            *last |= 1 << (7 - self.len % 8);
        }
        self.len += 1;
    }

    fn ue(&mut self, v: u32) {
        let v = v as u64 + 1;
        let n = 64 - v.leading_zeros() as usize;
        for _ in 1..n {
            self.bit(0);
        }
        for i in (0..n).rev() {
            self.bit((v >> i) as u32 & 1);
        }
    }
}

fn patch_sps_rbsp(rbsp: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut r = Reader { data: rbsp, pos: 0 };
    r.skip(4)?; // sps_video_parameter_set_id
    let sub_layers = r.bits(3)? as usize;
    r.skip(1)?; // sps_temporal_id_nesting_flag
    r.skip(96)?; // general profile, tier and level
    let mut present = Vec::with_capacity(sub_layers);
    for _ in 0..sub_layers {
        present.push((r.bit()?, r.bit()?));
    }
    if sub_layers > 0 {
        r.skip(2 * (8 - sub_layers))?;
    }
    for (profile, level) in present {
        r.skip(88 * profile as usize + 8 * level as usize)?;
    }
    r.ue()?; // sps_seq_parameter_set_id
    let chroma = r.ue()?;
    if chroma == 3 {
        r.skip(1)?; // separate_colour_plane_flag
    }
    let coded_w = r.ue()?;
    let coded_h = r.ue()?;
    let flag_pos = r.pos;
    if r.bit()? != 0 || coded_w < width || coded_h < height || (coded_w, coded_h) == (width, height)
    {
        return None;
    }
    let (sub_w, sub_h) = match chroma {
        1 => (2, 2),
        2 => (2, 1),
        _ => (1, 1),
    };
    if (coded_w - width) % sub_w != 0 || (coded_h - height) % sub_h != 0 {
        return None;
    }
    let stop = (0..rbsp.len() * 8)
        .rev()
        .find(|&i| rbsp[i / 8] >> (7 - i % 8) & 1 == 1)?;
    if stop < r.pos {
        return None;
    }

    let mut w = Writer::default();
    let mut copy = Reader { data: rbsp, pos: 0 };
    for _ in 0..flag_pos {
        w.bit(copy.bit()?);
    }
    w.bit(1);
    w.ue(0);
    w.ue((coded_w - width) / sub_w);
    w.ue(0);
    w.ue((coded_h - height) / sub_h);
    copy.pos = r.pos;
    while copy.pos <= stop {
        w.bit(copy.bit()?);
    }
    while w.len % 8 != 0 {
        w.bit(0);
    }
    Some(w.data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    // VPS + SPS + PPS as hevc_vaapi (FFmpeg 7.1.1, radeonsi) wrote them for a 1920x1080 input.
    const HEADERS: &str = "0000000140010c01ffff016000000300b000000300000300782c0900000001420101016000000300b00000030000030078a003c0801105892e490a5689a830303020000003002000000303d880000000014401c077c089";

    fn sps_dims(packet: &[u8]) -> (u32, u32, Option<(u32, u32, u32, u32)>) {
        let (s, e) = nal_units(packet)
            .into_iter()
            .find(|&(s, _)| (packet[s] >> 1) & 0x3f == 33)
            .unwrap();
        let rbsp = unescape(&packet[s + 2..e]);
        let mut r = Reader { data: &rbsp, pos: 0 };
        r.skip(4 + 3 + 1 + 96).unwrap();
        r.ue().unwrap();
        r.ue().unwrap();
        let (cw, ch) = (r.ue().unwrap(), r.ue().unwrap());
        let window = (r.bit().unwrap() == 1)
            .then(|| (r.ue().unwrap(), r.ue().unwrap(), r.ue().unwrap(), r.ue().unwrap()));
        (cw, ch, window)
    }

    #[test]
    fn a_1088_line_sps_gets_a_window_that_crops_it_to_1080() {
        let mut packet = hex(HEADERS);
        assert_eq!(sps_dims(&packet), (1920, 1088, None));
        let vps_before = nal_units(&packet)[0];
        let vps_before = packet[vps_before.0..vps_before.1].to_vec();

        assert!(set_conformance_window(&mut packet, 1920, 1080));
        assert_eq!(sps_dims(&packet), (1920, 1088, Some((0, 0, 0, 4))));
        let vps_after = nal_units(&packet)[0];
        assert_eq!(packet[vps_after.0..vps_after.1], vps_before[..]);

        assert!(!set_conformance_window(&mut packet, 1920, 1080));
    }

    #[test]
    fn a_stream_already_at_the_display_size_is_left_alone() {
        let mut packet = hex(HEADERS);
        let before = packet.clone();
        assert!(!set_conformance_window(&mut packet, 1920, 1088));
        assert_eq!(packet, before);
    }
}
