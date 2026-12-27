use super::Rgb;

// Positions on the unrolled 1536 × 1024 spread.
pub const CENTERS: &[f32] = &[418., 1123.];
pub const CROP_LEFT: u16 = 0;
pub const TEXT_WIDTH: f32 = 540.;
pub const TOP: f32 = 126.;
pub const END: f32 = 790.;
pub const FOOT: f32 = 814.;
pub const TURN: [f32; 2] = [59., 1477.];

pub const EM: f32 = 22.0;
pub const CELL: f32 = 9.5;
pub const LEADING: f32 = 1.36;
pub const INK: Rgb = [43, 26, 18];
pub const HEADING: Rgb = [91, 35, 25];

// Register the painted edges, gilding and corners on the flat leaves.
// The original picture already includes a crease and a deep stack of paper.
fn sample(position: f32, stops: &[(f32, f32)]) -> f32 {
    let (mut a, mut u) = stops[0];
    for &(b, v) in &stops[1..] {
        if position <= b {
            return u + (position - a) * (v - u) / (b - a);
        }
        (a, u) = (b, v);
    }
    u
}

pub(super) fn source_x(x: f32, y: f32) -> f32 {
    let body = sample(
        x,
        &[
            (0., 0.),
            (59., 110.),
            (85., 153.),
            (126., 201.),
            (326., 358.),
            (506., 546.),
            (708., 704.),
            (735., 738.),
            (768., 768.),
            (811., 812.),
            (834., 844.),
            (1049., 1016.),
            (1199., 1174.),
            (1414., 1343.),
            (1452., 1387.),
            (1477., 1426.),
            (1536., 1536.),
        ],
    );
    // Give the header its extra width in the gaps between the phases of the moon.
    let head = if y < 160. && (126. ..708.).contains(&x) {
        sample(
            x,
            &[
                (126., 201.),
                (279., 334.),
                (313., 352.),
                (519., 560.),
                (541., 568.),
                (708., 704.),
            ],
        )
    } else if y < 160. && (834. ..1414.).contains(&x) {
        sample(
            x,
            &[
                (834., 844.),
                (980., 983.),
                (1023., 1007.),
                (1221., 1205.),
                (1248., 1215.),
                (1414., 1343.),
            ],
        )
    } else {
        return body;
    };
    body + (head - body) * ((160. - y) / 42.).min(1.)
}

pub(super) fn source_y(x: f32, y: f32) -> f32 {
    let fold = (1. - (x - 768.).abs() / 180.).max(0.).powi(4);
    sample(
        y,
        &[
            (0., 0.),
            (15., 12. + 25. * fold),
            (40., 58. + 11. * fold),
            (103., 120.),
            (126., 151.),
            (781., 716.),
            (929., 877. + 14. * fold),
            (952., 906. + 68. * fold),
            (1024., 1024.),
        ],
    )
}
