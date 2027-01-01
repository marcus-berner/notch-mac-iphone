//! Sees that something was copied, and keeps it in the list of clips.rs. macOS tells nobody,
//! so it compares one number now and then.
use super::Hub;
use crate::clips::{Picture, What, add, dib};
use crate::data::clock::unix;
use crate::live::song::Cover;
use crate::mac;
use std::time::Duration;

const SMALL: usize = 64; // pixels of the little picture in the list
const LOOK: Duration = Duration::from_millis(700);
const OFF: Duration = Duration::from_secs(5); // the switch is off
const MOST: usize = 30_000_000; // pixels, a bigger picture is not kept
// password managers mark what nobody should keep
const PRIVATE: [&str; 3] = ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType", "com.agilebits.onepassword"];

pub fn run(hub: &Hub) {
    let mut seen = mac::clip_count();
    loop {
        let on = hub.look(|d| d.settings.clips);
        std::thread::sleep(if on { LOOK } else { OFF });
        let n = mac::clip_count();
        if n == seen {
            continue;
        }
        seen = n;
        if on && let Some(what) = read() {
            hub.live(|l| add(&mut l.clips, what, unix()));
        }
    }
}

/// None when it is private or no text and no picture.
fn read() -> Option<What> {
    let kinds = mac::clip_types();
    if kinds.iter().any(|k| PRIVATE.contains(&k.as_str())) {
        return None;
    }
    if let Some(b) = mac::clip_read("public.utf8-plain-text") {
        return Some(What::Text(String::from_utf8_lossy(&b).into_owned().into()));
    }
    if kinds.iter().any(|k| k == "public.file-url") {
        return None; // a copied file, its picture is only the icon
    }
    picture(pack(&mac::clip_picture()?)?)
}

/// A picture as the notch keeps it, 32 bits from the top down.
fn pack(c: &Cover) -> Option<Vec<u8>> {
    if c.w == 0 || c.h == 0 || c.w * c.h > MOST || c.bgra.len() != c.w * c.h * 4 {
        return None;
    }
    let mut b: Vec<u8> = [40, c.w as i32, -(c.h as i32), 1 | 32 << 16, 0, 0, 0, 0, 0, 0].iter().flat_map(|v: &i32| v.to_le_bytes()).collect();
    b.extend(&c.bgra);
    Some(b)
}

pub fn picture(b: Vec<u8>) -> Option<What> {
    let (w, h, _) = dib(&b)?;
    let small = small(&b)?.into();
    Some(What::Picture(Picture { w, h, dib: b, small }.into()))
}

/// The pixels again, None when it is not 24 or 32 bits.
pub fn unpack(b: &[u8]) -> Option<Cover> {
    let (w, h, from) = dib(b)?;
    let each = (u16::from_le_bytes([b[14], b[15]]) / 8) as usize;
    if each < 3 {
        return None;
    }
    let (row, down) = ((w * each).next_multiple_of(4), i32::from_le_bytes(b[8..12].try_into().ok()?) < 0);
    let mut bgra = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let at = from + row * if down { y } else { h - 1 - y };
        b[at..at + w * each].chunks_exact(each).for_each(|p| bgra.extend([p[0], p[1], p[2], 255]));
    }
    Some(Cover { w, h, bgra })
}

/// The middle square of it, for the list.
fn small(b: &[u8]) -> Option<Cover> {
    let all = unpack(b)?;
    let side = all.w.min(all.h);
    let (x, y) = ((all.w - side) / 2, (all.h - side) / 2);
    let bgra = (y..y + side).flat_map(|r| &all.bgra[(r * all.w + x) * 4..(r * all.w + x + side) * 4]).copied().collect();
    Some(Cover { w: SMALL, h: SMALL, bgra: Cover { w: side, h: side, bgra }.square(SMALL) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two by two, 24 bits, all red. No clipboard needed.
    #[test]
    fn a_copied_picture_gets_a_little_one_for_the_list() {
        let mut b: Vec<u8> = [40, 2, 2, 1 | 24 << 16, 0, 0, 0, 0, 0, 0].iter().flat_map(|v: &i32| v.to_le_bytes()).collect();
        b.extend([0, 0, 255, 0, 0, 255, 0, 0].repeat(2));
        let Some(What::Picture(p)) = picture(b) else { panic!("no picture") };
        assert_eq!((p.w, p.h, p.small.w), (2, 2, 64));
        assert!(p.small.bgra.as_chunks::<4>().0.iter().all(|c| *c == [0, 0, 255, 255]));
    }

    #[test]
    fn a_picture_comes_back_as_it_was() {
        let c = Cover { w: 3, h: 2, bgra: (0..24).map(|i| if i % 4 == 3 { 255 } else { i }).collect() };
        assert!(unpack(&pack(&c).unwrap()).unwrap() == c);
        assert!(pack(&Cover { w: 0, h: 0, bgra: vec![] }).is_none());
    }
}
