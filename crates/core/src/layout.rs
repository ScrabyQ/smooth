//! Islands in three groups. Position and length follow the selected screen edge.

use crate::config::Edge;
use crate::{rect, Rect};

impl Edge {
    pub fn vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// Swap screen axes for (along, across), or back. Order always runs to the right or down.
    pub fn axes<T>(self, x: T, y: T) -> (T, T) {
        if self.vertical() {
            (y, x)
        } else {
            (x, y)
        }
    }

    /// The same change of axes for a box. Only its placement changes, never the painting inside it.
    pub fn project(self, r: Rect) -> Rect {
        let (x, y) = self.axes(r.x, r.y);
        let (w, h) = self.axes(r.w, r.h);
        rect(x, y, w, h)
    }

    /// Sign of motion from the edge towards the middle of the screen.
    pub fn inward(self) -> f32 {
        match self {
            Self::Left | Self::Top => 1.0,
            Self::Right | Self::Bottom => -1.0,
        }
    }

    /// The point of the glass that stays put as it grows, in fractions of its width and height.
    pub fn anchor(self) -> (f32, f32) {
        self.axes(0.5, (1.0 - self.inward()) / 2.0)
    }

    pub fn depth(self, screen: Rect, x: f32, y: f32) -> f32 {
        let r = self.project(screen);
        let across = self.axes(x, y).1;
        if self.inward() > 0.0 {
            across - r.y
        } else {
            r.bottom() - across
        }
    }

    /// Place a length of the row at a fixed distance from the edge.
    pub fn dock(self, screen: Rect, start: f32, length: f32, inset: f32, thickness: f32) -> Rect {
        let r = self.project(screen);
        let across = if self.inward() > 0.0 { r.y + inset } else { r.bottom() - inset - thickness };
        self.project(rect(start, across, length, thickness))
    }

    /// The strip in desktop pixels, with exclusive right and bottom coordinates.
    pub fn strip(self, (x, y, w, h): (i32, i32, i32, i32), thickness: i32) -> (i32, i32, i32, i32) {
        let (u, v) = self.axes(x, y);
        let (length, depth) = self.axes(w, h);
        let t = thickness.clamp(0, depth);
        let start = if self.inward() > 0.0 { v } else { v + depth - t };
        let (left, top) = self.axes(u, start);
        let (right, bottom) = self.axes(u + length, start + t);
        (left, top, right, bottom)
    }

    /// Centre an upright panel on its owner, leaving the requested strip free for the bar.
    pub fn beside(self, screen: Rect, from: Rect, size: (f32, f32), inset: f32, margin: f32) -> Rect {
        let r = self.project(screen);
        let (length, thickness) = self.axes(size.0, size.1);
        let length = length.min((r.w - margin * 2.0).max(1.0));
        let thickness = thickness.min((r.h - inset - margin).max(1.0));
        let first = r.x + margin;
        let start = (self.project(from).cx() - length / 2.0).clamp(first, (r.right() - margin - length).max(first));
        self.dock(screen, start, length, inset, thickness)
    }

    /// Reach from a surface to the edge. For input only the outer half needs extending.
    pub fn to_edge(self, screen: Rect, r: Rect, half: bool) -> Rect {
        let span = self.project(r);
        let depth = self.depth(screen, r.cx(), r.cy()) + if half { 0.0 } else { span.h / 2.0 };
        self.dock(screen, span.x, span.w, 0.0, depth)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// The three rows of a bar, from left to right: one at each end, and one in the middle of the screen, which steps aside
/// only when one of the others needs the room. When nothing helps they are one long row, and never lie on each other.
pub fn rows<K: Copy>(parts: [&[Item<K>]; 3], width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    // Each with the gap behind it.
    let [left, middle, right] = parts.map(|v| v.iter().map(|i| i.w + gap).sum::<f32>());
    let centred = |w: f32| ((width - w + gap) / 2.0).round();
    let (from, to) = (margin + left, (width - margin + gap - right).floor());
    let starts = if from + middle <= to {
        [margin, centred(middle).min(to - middle).max(from), to]
    } else {
        let x = centred(left + middle + right);
        [x, x + left, x + left + middle]
    };
    let mut out = Vec::with_capacity(parts.iter().map(|p| p.len()).sum());
    for (v, mut x) in parts.into_iter().zip(starts) {
        for i in v {
            out.push(Placed { kind: i.kind, x, w: i.w });
            x += i.w + gap;
        }
    }
    out
}

/// Where a dragged island belongs, held with its middle at `x`: of all the places it could have, the one closest to
/// that. `parts` are the rows without it, `now` is where it was, and so is the answer: which row, and which number in it.
/// What the bar looks like in the meantime plays no part, so nothing can jump to and fro.
pub fn drop_at<K: Copy>(parts: [&[Item<K>]; 3], held: Item<K>, x: f32, now: (usize, usize), width: f32, gap: f32, margin: f32) -> (usize, usize) {
    let away = |(z, n): (usize, usize)| {
        let mut all = parts.map(<[_]>::to_vec);
        all[z].insert(n, held);
        let before: usize = all[..z].iter().map(Vec::len).sum();
        let p = rows([&all[0], &all[1], &all[2]], width, gap, margin)[before + n];
        (p.x + p.w / 2.0 - x).abs()
    };
    let places = (0..3).flat_map(|z| (0..=parts[z].len()).map(move |n| (z, n)));
    // On a full bar the end of one row and the beginning of the next are the same place.
    let least = |p: &(usize, usize)| away(*p) - if *p == now { 1.0 } else { 0.0 };
    places.min_by(|a, b| least(a).total_cmp(&least(b))).unwrap_or(now)
}

/// One island of a bar takes a different width, and those it would touch make room. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(p) = row.iter().find(|p| p.kind == who) else { return row.to_vec() };
    let last = (width - margin - w).max(margin);
    make_room(row, Placed { x: (p.x + (p.w - w) * hold).round().clamp(margin, last), w, ..*p }, width, gap, margin)
}

/// One island of a bar is somewhere else now, or larger, and the others give way as far as it touches them.
pub fn make_room<K: Copy + PartialEq>(row: &[Placed<K>], new: Placed<K>, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == new.kind) else { return row.to_vec() };
    let mut out = vec![new];
    let mut x = new.x;
    for p in row[..at].iter().rev() {
        x = (x - gap - p.w).min(p.x);
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for p in &row[at + 1..] {
        x = x.max(p.x);
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

/// `now` is a new order for some of `all`: they share the places they had, and those that are new come last.
pub fn reorder(all: &[String], now: &[String]) -> Vec<String> {
    let mut next = now.iter();
    let mut out: Vec<String> = all.iter().filter_map(|k| if now.contains(k) { next.next() } else { Some(k) }).cloned().collect();
    out.extend(next.cloned());
    out
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

/// How high the window that draws is to be, on a screen of `full`. `rest`: what the bar needs, or `None` while something is open
/// that can be anywhere. It grows at once, and shrinks only when nothing moves any more.
pub fn show_height(now: i32, rest: Option<i32>, full: i32, still: bool) -> i32 {
    let want = rest.map_or(full, |r| r.clamp(1, full.max(1)));
    if want > now || still {
        want
    } else {
        now
    }
}

/// How much of a screen's height is left above the keyboard on it, both as `left, top, right, bottom`.
/// A small keyboard that floats somewhere, or one on another screen, takes nothing.
pub fn above_keyboard(screen: (i32, i32, i32, i32), keyboard: (i32, i32, i32, i32)) -> i32 {
    let (left, top, right, bottom) = screen;
    let whole = bottom - top;
    let across = keyboard.2.min(right) - keyboard.0.max(left);
    let docked = keyboard.1 > top && keyboard.1 < bottom && keyboard.3 >= bottom - 8 && across * 2 > right - left;
    if docked {
        // On a very low screen there is no place for both.
        (keyboard.1 - top).max(whole / 3)
    } else {
        whole
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_and_depth_share_the_same_desktop_coordinates() {
        let desktop = (-1920, -240, 1920, 1080);
        let screen = rect(-1920.0, -240.0, 1920.0, 1080.0);
        for (edge, expected, anchor) in [
            (Edge::Bottom, (-1920, 753, 0, 840), (0.5, 1.0)),
            (Edge::Top, (-1920, -240, 0, -153), (0.5, 0.0)),
            (Edge::Left, (-1920, -240, -1833, 840), (0.0, 0.5)),
            (Edge::Right, (-87, -240, 0, 840), (1.0, 0.5)),
        ] {
            assert_eq!(edge.anchor(), anchor);
            assert_eq!(edge.strip(desktop, 87), expected);
            assert_eq!(edge.project(edge.project(screen)), screen);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let thickness = (58.0_f32 * scale).round() as i32;
                let (l, t, r, b) = edge.strip(desktop, thickness);
                let strip = rect(l as f32, t as f32, (r - l) as f32, (b - t) as f32);
                assert_eq!(edge.depth(screen, strip.cx(), strip.cy()), thickness as f32 / 2.0);
                let line = edge.project(screen);
                assert_eq!(strip, edge.dock(screen, line.x, line.w, 0.0, thickness as f32));
            }
        }
    }

    #[test]
    fn side_panels_grow_inward_and_stay_inside_their_monitor() {
        let screen = rect(-720.0, -120.0, 720.0, 960.0);
        for edge in [Edge::Left, Edge::Right] {
            for y in [-120.0, 248.0, 800.0] {
                let owner = edge.dock(screen, y, 40.0, 11.0, 40.0);
                let p = edge.beside(screen, owner, (384.0, 500.0), 64.0, 8.0);
                assert_eq!((p.w, p.h), (384.0, 500.0));
                assert_eq!(p.cy(), owner.cy().clamp(138.0, 582.0));
                assert_eq!(edge.depth(screen, p.cx(), p.cy()) - p.w / 2.0, 64.0);
                assert_eq!(edge.beside(screen, owner, (999.0, 999.0), 64.0, 8.0), rect(if edge == Edge::Left { -656.0 } else { -712.0 }, -112.0, 648.0, 944.0));
                let bridge = edge.to_edge(screen, owner, true);
                let x = if edge == Edge::Left { -720.0 } else { -1.0 };
                assert!(bridge.contains(x, y));
                assert!(!bridge.contains(x, owner.bottom()));
                assert_eq!(bridge.w, 31.0);
                assert_eq!(edge.to_edge(screen, p, false).w, 448.0);
            }
        }
    }

    #[test]
    fn the_pointer_crosses_neighbours_down_the_column() {
        for edge in [Edge::Left, Edge::Right] {
            let screen = rect(0.0, 0.0, 1920.0, 800.0);
            let slots = rows([&[], &[it('a', 42.0), it('b', 42.0), it('c', 42.0)], &[]], screen.h, 0.0, 0.0);
            let centres: Vec<_> = slots.iter().map(|s| edge.project(edge.dock(screen, s.x, s.w, 11.0, 40.0)).cx()).collect();
            assert_eq!(centres, [358.0, 400.0, 442.0]);
            assert_eq!(drop_index(&centres, 1, edge.axes(1000.0, 401.0).0), 1);
            assert_eq!(drop_index(&centres, 1, edge.axes(2.0, 443.0).0), 2);
            assert_eq!(drop_index(&centres, 1, edge.axes(1919.0, 357.0).0), 0);
        }
    }

    #[test]
    fn a_docked_keyboard_takes_room_and_a_floating_one_does_not() {
        let screen = (0, 0, 2880, 1920);
        assert_eq!(above_keyboard(screen, (0, 1100, 2880, 1920)), 1100);
        assert_eq!(above_keyboard(screen, (1800, 1300, 2700, 1800)), 1920);
        assert_eq!(above_keyboard(screen, (0, 200, 2880, 1920)), 640);
        // Hidden below the edge, and on the screen next to it.
        assert_eq!(above_keyboard(screen, (0, 1920, 2880, 2700)), 1920);
        assert_eq!(above_keyboard(screen, (2880, 1100, 5760, 1920)), 1920);
        assert_eq!(above_keyboard((-1920, -200, 0, 880), (-1920, 500, 0, 880)), 700);
    }
    #[test]
    fn who_is_away_keeps_the_place() {
        let s = |v: &str| v.chars().map(String::from).collect::<Vec<_>>();
        assert_eq!(reorder(&s("axbyc"), &s("cab")), s("cxayb"));
        assert_eq!(reorder(&s("ax"), &s("nam")), s("nxam"));
        assert_eq!(reorder(&[], &s("ab")), s("ab"));
    }
    #[test]
    fn the_drawing_window_is_no_larger_than_the_bar_at_rest() {
        assert_eq!(show_height(1080, Some(94), 1080, true), 94);
        // A panel opens: there is room before it is drawn. It closes: the room stays until it is gone.
        assert_eq!(show_height(94, None, 1080, false), 1080);
        assert_eq!(show_height(1080, Some(94), 1080, false), 1080);
        // A notification makes the pill taller.
        assert_eq!(show_height(94, Some(110), 1080, false), 110);
        assert_eq!(show_height(94, Some(2000), 1080, true), 1080);
    }
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    fn row(items: &[Item<char>], width: f32) -> Vec<Placed<char>> {
        rows([&[], items, &[]], width, 8.0, 8.0)
    }
    fn names(p: &[Placed<char>]) -> String {
        p.iter().map(|p| p.kind).collect()
    }
    #[test]
    fn the_middle_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            // Too narrow a screen loses the same on both sides.
            for w in [1920.0, 400.0] {
                let p = row(&items, w);
                let last = p.last().unwrap();
                assert!(even(&p) && p.len() == items.len(), "{p:?}");
                assert!((p[0].x - (w - last.x - last.w)).abs() <= 1.0, "{p:?}");
            }
        }
    }
    #[test]
    fn the_rows_at_the_ends_stay_there() {
        let (l, m, r) = ([it('d', 100.0)], [it('p', 200.0), it('a', 300.0)], [it('t', 60.0), it('s', 140.0)]);
        let p = rows([&l, &m, &r], 1920.4, 8.0, 8.0);
        assert_eq!((names(&p).as_str(), p[0].x, p[1].x, p[4].x + p[4].w), ("dpats", 8.0, 706.0, 1912.0));
        // Too little room for the middle to be in the middle: it goes as far aside as it has to.
        let p = rows([&l, &m, &r], 900.0, 8.0, 8.0);
        assert_eq!((p[0].x, p[1].x, p[3].x, p[2].x + p[2].w), (8.0, 168.0, 684.0, 676.0));
        for w in (300..2000).step_by(7) {
            for parts in [[&l[..], &m, &r], [&l, &m, &[]], [&[], &m, &r], [&m, &[], &l], [&[], &[], &m]] {
                let p = rows(parts, w as f32, 8.0, 8.0);
                assert!(p.windows(2).all(|w| w[1].x - w[0].x - w[0].w >= 8.0), "{p:?} on {w}");
                let all: f32 = p.iter().map(|p| p.w + 8.0).sum::<f32>() + 8.0;
                assert!(all > w as f32 || p[0].x >= 8.0 && p.iter().all(|p| p.x + p.w <= w as f32 - 8.0), "{p:?} on {w}");
            }
        }
    }
    #[test]
    fn a_dragged_island_takes_the_place_closest_to_the_hand() {
        let (l, m, r) = ([it('d', 100.0)], [it('p', 200.0), it('a', 300.0)], [it('s', 140.0)]);
        let at = |held, parts, x, now| drop_at(parts, held, x, now, 1920.0, 8.0, 8.0);
        let c = |x| at(it('c', 120.0), [&l, &m, &r], x, (1, 2));
        // From one end of the bar to the other.
        let mut way: Vec<_> = (0..1920).map(|x| c(x as f32)).collect();
        way.dedup();
        assert_eq!(way, [(0, 0), (0, 1), (1, 0), (1, 1), (1, 2), (2, 0), (2, 1)]);
        // With nothing at the end yet, it is enough to come closer to that than to the row in the middle.
        assert_eq!(at(it('p', 200.0), [&[], &m[1..], &[]], 350.0, (1, 0)), (0, 0));
        assert_eq!(at(it('p', 200.0), [&[], &m[1..], &[]], 600.0, (1, 0)), (1, 0));
        // What is held at its far end can still be pushed into the corner of a narrow screen.
        let wide = |x, now| drop_at([&[], &[it('s', 230.0), it('p', 230.0)], &[]], it('a', 700.0), x, now, 1366.0, 8.0, 8.0);
        assert_eq!((wide(445.0, (1, 0)), wide(370.0, (1, 0)), wide(1000.0, (1, 0))), ((1, 0), (0, 0), (2, 0)));
        // Where two places are the same nobody moves for nothing.
        let full = |now| drop_at([&[it('d', 400.0)], &[it('p', 392.0)], &[]], it('c', 176.0), 504.0, now, 1000.0, 8.0, 8.0);
        assert_eq!((full((0, 1)), full((1, 0))), ((0, 1), (1, 0)));
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn a_panel_at_one_end_leaves_the_others_alone_until_it_touches_them() {
        let r = rows([&[it('d', 100.0)], &[it('p', 200.0)], &[it('t', 60.0), it('s', 140.0)]], 1920.0, 8.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1920.0, 8.0, 8.0);
        assert_eq!((&p[..2], p[2].x, p[3].x), (&r[..2], 1444.0, 1512.0));
        let p = grow(&r, 'd', 1000.0, 0.0, 1920.0, 8.0, 8.0);
        assert_eq!((p[0].x, p[1].x, &p[2..]), (8.0, 1016.0, &r[2..]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(names(&p), "spa", "the outermost gives way");
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
