//! The cursor's own shape (Adjust thickness, Rounded corners) and the trail it leaves when it
//! moves (Cursor shader), both local display options of Settings → Terminal → Cursor. A trail
//! is drawn over the rows and under the cursor, and nothing in a cell changes for it.
use crate::app::theme::rgb;
use rex_rune::{
    settings::terminal::{CursorShader, TerminalConfig},
    terminal::CursorShape,
};
use rune::{El, ElementShader, ShaderSpec, el, shape::Shape};
use std::sync::LazyLock;

/// How far a glow reaches past the trail, in points.
const GLOW: f32 = 10.;

/// How the cursor's shapes are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CursorForm {
    /// A bar's width and an underline's height, in points.
    pub thickness: f32,
    pub rounded: bool,
}

impl Default for CursorForm {
    fn default() -> Self {
        Self::of(&TerminalConfig::default())
    }
}

impl CursorForm {
    pub fn of(config: &TerminalConfig) -> Self {
        Self {
            thickness: config.cursor_thickness() as f32,
            rounded: config.cursor_rounded,
        }
    }

    /// Where `shape` is in a cell of this size: x, y, width and height.
    pub fn rect(self, shape: CursorShape, (cw, ch): (f32, f32)) -> [f32; 4] {
        match shape {
            CursorShape::Block | CursorShape::Hollow => [0., 0., cw, ch],
            CursorShape::Bar => [0., 0., self.thickness.min(cw), ch],
            CursorShape::Underline => {
                let height = self.thickness.min(ch);
                [0., ch - height, cw, height]
            }
        }
    }

    pub fn radius(self, shape: CursorShape, cell: (f32, f32)) -> f32 {
        let [_, _, w, h] = self.rect(shape, cell);
        match shape {
            _ if !self.rounded => 0.,
            CursorShape::Block | CursorShape::Hollow => w.min(h) * 0.25,
            CursorShape::Bar | CursorShape::Underline => w.min(h) / 2.,
        }
    }
}

/// A trail on its way to the cursor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trail {
    pub shader: CursorShader,
    /// The end that follows, in cells from the pane's top left corner.
    pub tail: (f32, f32),
    /// The clock, for what flickers.
    pub time: f32,
}

/// The outline swept by a `size` box on its way from `a` to `b`, in order: six corners, some
/// of them in one place when the move is straight.
fn swept(a: [f32; 2], b: [f32; 2], [w, h]: [f32; 2]) -> [[f32; 2]; 6] {
    let ([ax, ay], [bx, by]) = if b[0] < a[0] { (b, a) } else { (a, b) };
    if by >= ay {
        [
            [ax, ay],
            [ax + w, ay],
            [bx + w, by],
            [bx + w, by + h],
            [bx, by + h],
            [ax, ay + h],
        ]
    } else {
        [
            [ax, ay],
            [bx, by],
            [bx + w, by],
            [bx + w, by + h],
            [ax + w, ay + h],
            [ax, ay + h],
        ]
    }
}

/// `trail` behind the cursor at `head` (in cells). Where shaders cannot run it is a plain
/// translucent shape.
pub fn trail_el(
    trail: Trail,
    head: (f32, f32),
    shape: CursorShape,
    cell: (f32, f32),
    form: CursorForm,
    color: u32,
) -> El {
    let [x, y, w, h] = form.rect(shape, cell);
    let place = |(col, row): (f32, f32)| [col * cell.0 + x, row * cell.1 + y];
    let (from, to) = (place(trail.tail), place(head));
    let left = from[0].min(to[0]) - GLOW;
    let top = from[1].min(to[1]) - GLOW;
    let local = |[x, y]: [f32; 2]| [x - left, y - top];
    let (from, to) = (local(from), local(to));
    let corners = swept(from, to, [w, h]);
    // A trail about to reach the cursor goes out rather than stopping at full strength.
    let far = (trail.tail.0 - head.0).hypot(trail.tail.1 - head.1);
    let strength = far.min(1.);
    let channel = |shift: u32| ((color >> shift) & 0xff) as f32 / 255.;
    let kind = match trail.shader {
        CursorShader::Off | CursorShader::Smear => 0.,
        CursorShader::Blaze => 1.,
        CursorShader::Frozen => 2.,
    };
    let mut shader = ElementShader::new(&*SPEC);
    for corner in corners {
        shader = shader.uniform_vec2(corner);
    }
    let middle = |[x, y]: [f32; 2]| [x + w / 2., y + h / 2.];
    el().absolute(left, top)
        .size(
            (from[0] - to[0]).abs() + w + 2. * GLOW,
            (from[1] - to[1]).abs() + h + 2. * GLOW,
        )
        .inert()
        .shape(Shape::new().fill(corners.to_vec(), rgb(color).alpha(0.35 * strength)))
        .shader(
            shader
                .uniform_vec4([channel(16), channel(8), channel(0), strength])
                .uniform_vec2(middle(from))
                .uniform_vec2(middle(to))
                .uniform_f32(kind)
                .uniform_f32(trail.time)
                .uniform_f32(GLOW),
        )
}

static SPEC: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(WGSL));

const WGSL: &str = r#"
fn corner(i: u32) -> vec2<f32> {
    return vec2<f32>(rune_param(2u * i), rune_param(2u * i + 1u));
}

// The distance to the swept outline, negative inside.
fn outline(p: vec2<f32>) -> f32 {
    var near = dot(p - corner(0u), p - corner(0u));
    var side = 1.0;
    var j = 5u;
    for (var i = 0u; i < 6u; i++) {
        let a = corner(i);
        let b = corner(j);
        let e = b - a;
        let w = p - a;
        let off = w - e * clamp(dot(w, e) / max(dot(e, e), 0.000001), 0.0, 1.0);
        near = min(near, dot(off, off));
        let up = p.y >= a.y;
        let down = p.y < b.y;
        let turn = e.x * w.y > e.y * w.x;
        if ((up && down && turn) || (!up && !down && !turn)) {
            side = -side;
        }
        j = i;
    }
    return side * sqrt(near);
}

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = in.uv * u_rune.size;
    let ink = vec3<f32>(rune_param(12u), rune_param(13u), rune_param(14u));
    let strength = rune_param(15u);
    let tail = vec2<f32>(rune_param(16u), rune_param(17u));
    let head = vec2<f32>(rune_param(18u), rune_param(19u));
    let kind = rune_param(20u);
    let time = rune_param(21u);
    let reach = rune_param(22u);

    let d = outline(p);
    let way = head - tail;
    let along = clamp(dot(p - tail, way) / max(dot(way, way), 0.000001), 0.0, 1.0);
    let fade = pow(along, 1.5) * strength;
    let core = 1.0 - smoothstep(-0.7, 0.7, d);
    let out = max(d, 0.0);
    let glow = exp(-out / (reach * 0.35)) * (1.0 - smoothstep(0.0, reach, out));

    if (kind < 0.5) {
        return rune_from_srgb(vec4<f32>(ink, 0.6 * core * fade));
    }
    if (kind < 1.5) {
        let flame = 0.75 + 0.4 * noise(p * vec2<f32>(0.07, 0.12) + vec2<f32>(0.0, 9.0 * time));
        let heat = clamp(along * flame, 0.0, 1.0);
        let low = mix(vec3<f32>(0.85, 0.12, 0.05), vec3<f32>(1.0, 0.5, 0.08), heat);
        let fire = mix(low, vec3<f32>(1.0, 0.85, 0.4), pow(heat, 4.0));
        return rune_from_srgb(vec4<f32>(fire, (0.45 * core + 0.45 * glow) * flame * fade));
    }
    let ice = mix(vec3<f32>(0.22, 0.5, 1.0), vec3<f32>(0.8, 0.96, 1.0), along * along);
    let grain = floor(p / 2.5);
    let spark = smoothstep(0.93, 1.0, hash(grain + floor(time * 14.0) * 7.0));
    let a = (0.4 * core + 0.35 * glow) * fade + 0.8 * spark * glow * sqrt(along) * strength;
    return rune_from_srgb(vec4<f32>(mix(ice, vec3<f32>(1.0), spark), a));
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swept_outline_is_convex_and_holds_both_ends() {
        let size = [8., 16.];
        for to in [
            [50., 0.],
            [-50., 0.],
            [0., 40.],
            [0., -40.],
            [50., 40.],
            [-50., 40.],
            [50., -40.],
            [-50., -40.],
        ] {
            let corners = swept([0., 0.], to, size);
            for i in 0..6 {
                let (a, b) = (corners[i], corners[(i + 1) % 6]);
                for start in [[0., 0.], to] {
                    for [dx, dy] in [[0., 0.], [size[0], 0.], [0., size[1]], size] {
                        let q = [start[0] + dx, start[1] + dy];
                        let turn = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
                        assert!(turn >= -0.01, "{to:?}: {q:?} is outside {a:?}..{b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_form_keeps_to_its_cell() {
        let form = CursorForm {
            thickness: 10.,
            rounded: true,
        };
        let cell = (7., 16.);
        assert_eq!(form.rect(CursorShape::Bar, cell), [0., 0., 7., 16.]);
        assert_eq!(form.rect(CursorShape::Underline, cell), [0., 6., 7., 10.]);
        assert_eq!(form.radius(CursorShape::Underline, cell), 3.5);
        assert_eq!(CursorForm::default().radius(CursorShape::Block, cell), 0.);
    }
}
