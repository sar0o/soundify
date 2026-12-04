//! GPU efektleri (egui_glow geri çağrıları):
//! - **Akışkan zemin**: alan bükmeli (domain warping) fbm gölgelendiricisi; büyük oynatıcının
//!   "tema" zemini ve eski Odak temasının mermer görünümü. Renkleri kapaktan gelir.
//! - **Mat cam**: oynatıcı çubuğunun arkasında kalan çerçeve parçası kopyalanır, dörtte bir
//!   boyuta indirilip iki kez Gauss bulanıklığından geçirilir, yuvarlak köşeli maskeyle hafif
//!   doygunluk, beyaz tonlama ve ince grenle geri çizilir (Apple'ın "material" görünümü).
//!
//! Gölgelendirici derlenemezse (eski GLSL, sürücü sorunu) `Failed` olur ve çağıran düz boyamaya
//! düşer. Arayüz testlerinde GL yok: geri çağrılar hiç çalışmaz, efektler `Pending` kalır.

use std::sync::{Arc, Mutex};

use eframe::{
    egui::{self, Color32, Rect},
    egui_glow,
    glow::{self, HasContext},
};

enum Slot<T> {
    Pending,
    Ready(T),
    Failed,
}

/// Uygulamanın GPU efektleri; geri çağrılarla paylaşılır.
#[derive(Clone)]
pub(crate) struct Gfx {
    fluid: Arc<Mutex<Slot<Fluid>>>,
    glass: Arc<Mutex<Slot<Glass>>>,
}

impl Default for Gfx {
    fn default() -> Self {
        Self { fluid: Arc::new(Mutex::new(Slot::Pending)), glass: Arc::new(Mutex::new(Slot::Pending)) }
    }
}

/// Akışkan zeminin paleti: [zemin, renk 1, renk 2, vurgu], 0..1.
pub(crate) type Palette4 = [[f32; 3]; 4];

impl Gfx {
    /// Akışkan zemini `rect`'e (köşe yarıçaplı) çiz. Efekt kullanılamıyorsa false (çağıran
    /// kendi yedeğini boyar).
    /// `energy`: müziğin yumuşatılmış gücü (0..1). `light`: Hafif profil, çeyrek çözünürlükte çizilir
    /// (desen yumuşak, fark edilmez; çizim tamponu dörtte bir).
    pub(crate) fn fluid(&self, ui: &egui::Ui, rect: Rect, radius: f32, t: f32, pal: Palette4, energy: f32, light: bool) -> bool {
        if matches!(*self.fluid.lock().unwrap(), Slot::Failed) {
            return false;
        }
        let slot = self.fluid.clone();
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let mut s = slot.lock().unwrap();
            if matches!(*s, Slot::Pending) {
                *s = match unsafe { Fluid::new(gl) } {
                    Ok(f) => Slot::Ready(f),
                    Err(e) => {
                        log::warn!("akışkan zemin gölgelendiricisi derlenemedi: {e}");
                        Slot::Failed
                    }
                };
            }
            if let Slot::Ready(f) = &mut *s {
                unsafe { f.paint(gl, &info, radius * info.pixels_per_point, t, &pal, energy, if light { 4 } else { 2 }) };
            }
        });
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(cb) });
        true
    }

    /// `rect`'in arkasında kalanı bulanıklaştırıp mat cam olarak çiz. `tint`: üstüne binen
    /// renk (alfası yoğunluk), `blur`: 0..1 bulanıklık gücü. Kullanılamıyorsa false.
    pub(crate) fn glass(&self, ui: &egui::Ui, rect: Rect, radius: f32, tint: Color32, blur: f32) -> bool {
        if matches!(*self.glass.lock().unwrap(), Slot::Failed) {
            return false;
        }
        let slot = self.glass.clone();
        let tint = tint.to_srgba_unmultiplied().map(|c| c as f32 / 255.0);
        // Pencere arkadayken arkadaki içerik pek değişmez: bulanıklık 10 Hz'de yenilenir.
        let refresh = if super::ds::background() >= 1 { 0.1 } else { 0.0 };
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let mut s = slot.lock().unwrap();
            if matches!(*s, Slot::Pending) {
                *s = match unsafe { Glass::new(gl) } {
                    Ok(g) => Slot::Ready(g),
                    Err(e) => {
                        log::warn!("mat cam gölgelendiricisi derlenemedi: {e}");
                        Slot::Failed
                    }
                };
            }
            if let Slot::Ready(g) = &mut *s {
                unsafe { g.paint(gl, &info, radius * info.pixels_per_point, tint, blur, refresh) };
            }
        });
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(cb) });
        true
    }

    /// Mat cam bu makinede çalışmıyor (gölgelendirici derlenemedi).
    pub(crate) fn glass_failed(&self) -> bool {
        matches!(*self.glass.lock().unwrap(), Slot::Failed)
    }
}

/// GLSL başlığı (sürüm, gömülü sistemlerde hassasiyet) ve program derleme.
unsafe fn program(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
    let version = egui_glow::ShaderVersion::get(gl);
    if !version.is_new_shader_interface() {
        return Err(format!("eski GLSL ({version:?})"));
    }
    let header = format!("{}{}", version.version_declaration(), if version.is_embedded() { "precision highp float;\n" } else { "" });
    unsafe {
        let program = gl.create_program()?;
        let mut shaders = Vec::new();
        for (kind, src) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, &format!("{header}{src}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                return Err(gl.get_shader_info_log(s));
            }
            gl.attach_shader(program, s);
            shaders.push(s);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        Ok(program)
    }
}

/// Bütün görünümü kaplayan tek üçgen; `v_uv` 0..1 (sol alt köken).
const VERTEX: &str = r#"
out vec2 v_uv;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

/// Yuvarlak köşeli kutu için işaretli uzaklık (piksel): içi negatif.
const SDF: &str = r#"
float rounded_box(vec2 p, vec2 size, float r) {
    vec2 q = abs(p - size * 0.5) - size * 0.5 + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
"#;

// ---------------------------------------------------------------- akışkan zemin

struct Fluid {
    program: glow::Program,
    vao: glow::VertexArray,
    u_res: Option<glow::UniformLocation>,
    u_radius: Option<glow::UniformLocation>,
    u_time: Option<glow::UniformLocation>,
    u_mask: Option<glow::UniformLocation>,
    u_energy: Option<glow::UniformLocation>,
    u_cols: [Option<glow::UniformLocation>; 4],
    /// Yarım çözünürlükte çizim hedefi ve onu yuvarlak köşeli maskeyle büyüten program: zemin
    /// yumuşak bir desen, tam çözünürlükte piksel başına 30 gürültü okuması (Retina'da milyonlarca
    /// piksel) ekran kartını gereksiz yere yoruyordu.
    target: Target,
    blit: glow::Program,
    u_blit_tex: Option<glow::UniformLocation>,
    u_blit_res: Option<glow::UniformLocation>,
    u_blit_radius: Option<glow::UniformLocation>,
}

/// Yarım çözünürlükteki akışkan zemini büyüt, köşeleri kırp, ince gren ekle.
const FLUID_BLIT: &str = r#"
in vec2 v_uv;
out vec4 frag;
uniform sampler2D u_tex;
uniform vec2 u_res;
uniform float u_radius;
float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}
// Kübik B-spline büyütme (doğrusal süzgeçle 4 okuma): yarım/çeyrek çözünürlükten büyütülen
// desende doğrusal büyütmenin baklava izleri kalmıyor, geçişler ipek gibi.
vec3 bicubic(vec2 uv) {
    vec2 size = vec2(textureSize(u_tex, 0));
    vec2 px = uv * size - 0.5;
    vec2 f = fract(px);
    px -= f;
    vec2 f2 = f * f;
    vec2 f3 = f2 * f;
    vec2 w0 = (1.0 - 3.0 * f + 3.0 * f2 - f3) / 6.0;
    vec2 w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    vec2 w2 = (1.0 + 3.0 * f + 3.0 * f2 - 3.0 * f3) / 6.0;
    vec2 w3 = f3 / 6.0;
    vec2 s0 = w0 + w1;
    vec2 s1 = w2 + w3;
    vec2 c0 = (px - 0.5 + w1 / s0) / size;
    vec2 c1 = (px + 1.5 + w3 / s1) / size;
    vec3 a = texture(u_tex, c0).rgb;
    vec3 b = texture(u_tex, vec2(c1.x, c0.y)).rgb;
    vec3 c = texture(u_tex, vec2(c0.x, c1.y)).rgb;
    vec3 d = texture(u_tex, c1).rgb;
    float sx = s0.x / (s0.x + s1.x);
    float sy = s0.y / (s0.y + s1.y);
    return mix(mix(d, c, sx), mix(b, a, sx), sy);
}
void main() {
    vec3 col = bicubic(v_uv) + (hash(gl_FragCoord.xy) - 0.5) / 128.0;
    float a = 1.0 - smoothstep(-1.0, 0.5, rounded_box(v_uv * u_res, u_res, u_radius));
    frag = vec4(col * a, a);
}
"#;

/// Inigo Quilez'in alan bükme tekniği: fbm'i kendi çıktısıyla iki kez bükmek mermer/yağ
/// boyası görünümü verir. Renkler kapağın üç renginden bir rampa; yüzeyin eğiminden (dFdx/dFdy)
/// çıkan normalle saten bir parıltı. `u_energy` (müziğin gücü, yumuşatılmış) bükmeyi ve parıltıyı
/// biraz artırır: zemin şarkıyla nefes alır ama oynamaz.
const FLUID: &str = r#"
in vec2 v_uv;
out vec4 frag;
uniform vec2 u_res;
uniform float u_radius;
uniform float u_time;
uniform vec3 u_base;
uniform vec3 u_c1;
uniform vec3 u_c2;
uniform vec3 u_c3;
uniform float u_mask;
uniform float u_energy;

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}
float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}
float fbm(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    mat2 m = mat2(1.6, 1.2, -1.2, 1.6);
    for (int i = 0; i < 5; i++) {
        v += a * noise(p);
        p = m * p;
        a *= 0.5;
    }
    return v;
}
vec2 warp(vec2 p, float t) {
    return vec2(fbm(p + vec2(0.0, t)), fbm(p + vec2(5.2, 1.3) - 0.8 * t));
}
void main() {
    vec2 p = (v_uv - 0.5) * vec2(u_res.x / u_res.y, 1.0) * 2.2;
    float t = u_time * 0.045;
    vec2 q = warp(p, t);
    vec2 r = vec2(fbm(p + 3.6 * q + vec2(1.7, 9.2) + 0.15 * t),
                  fbm(p + 3.6 * q + vec2(8.3, 2.8) - 0.126 * t));
    float f = fbm(p + (3.4 + 0.9 * u_energy) * r);
    vec3 col = mix(u_base, u_c1, smoothstep(0.18, 0.62, f));
    col = mix(col, u_c2, smoothstep(0.45, 1.05, length(q)) * 0.8);
    col = mix(col, u_c3, smoothstep(0.55, 0.95, r.y) * 0.55);
    // Saten ışık: yüzeyin eğimi normal olur, sol üstten gelen ışık kıvrımlarda parlar. Eğim
    // bükülmemiş alandan (q) alınır: bükülmüş alanın ince oktavları düşük çözünürlükte kum
    // gibi beneklenir; q geniş, ipek gibi kıvrımlar verir. Eğim komşu noktalardan hesaplanır:
    // dFdx/dFdy 2×2 piksellik bloklarda sabit kalıyor, yarım çözünürlükten büyütülünce parıltı
    // 4×4'lük kareler hâlinde (Hafif'te 8×8) "piksel piksel" görünüyordu.
    float h = length(q);
    float e = 2.2 / u_res.y;
    vec2 g = vec2(length(warp(p + vec2(e, 0.0), t)) - h, length(warp(p + vec2(0.0, e), t)) - h) * u_res.y * 0.55;
    vec3 n = normalize(vec3(-g, 1.0));
    float spec = pow(max(dot(n, normalize(vec3(-0.45, 0.55, 0.75))), 0.0), 9.0);
    col += spec * smoothstep(0.25, 0.75, f) * (0.10 + 0.16 * u_energy) * mix(vec3(1.0), u_c1, 0.4);
    col *= (f * f * f + 0.6 * f * f + 0.5 * f) * 1.75 + 0.12;
    col = max(col, u_base * 0.9);
    vec2 c = v_uv - 0.5;
    col *= 1.0 - dot(c, c) * 0.9;
    col += (hash(gl_FragCoord.xy) - 0.5) / 128.0 * u_mask;
    float a = mix(1.0, 1.0 - smoothstep(-1.0, 0.5, rounded_box(v_uv * u_res, u_res, u_radius)), u_mask);
    frag = vec4(col * a, a);
}
"#;

impl Fluid {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let blit = program(gl, VERTEX, &format!("{SDF}{FLUID_BLIT}"))?;
            let program = program(gl, VERTEX, &format!("{SDF}{FLUID}"))?;
            let u = |n: &str| gl.get_uniform_location(program, n);
            Ok(Self {
                program,
                vao: gl.create_vertex_array()?,
                u_res: u("u_res"),
                u_radius: u("u_radius"),
                u_time: u("u_time"),
                u_mask: u("u_mask"),
                u_energy: u("u_energy"),
                u_cols: [u("u_base"), u("u_c1"), u("u_c2"), u("u_c3")],
                target: Target::new(gl, true)?,
                u_blit_tex: gl.get_uniform_location(blit, "u_tex"),
                u_blit_res: gl.get_uniform_location(blit, "u_res"),
                u_blit_radius: gl.get_uniform_location(blit, "u_radius"),
                blit,
            })
        }
    }

    unsafe fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, radius: f32, t: f32, pal: &Palette4, energy: f32, div: i32) {
        let vp = info.viewport_in_pixels();
        let (w, h) = (vp.width_px.max(1), vp.height_px.max(1));
        let (hw, hh) = ((w / div).max(1), (h / div).max(1));
        unsafe {
            let prev = gl.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING);
            let scissor = gl.is_enabled(glow::SCISSOR_TEST);
            // 1) Yarım çözünürlükte, maskesiz.
            self.target.ensure(gl, hw, hh);
            gl.bind_framebuffer(glow::FRAMEBUFFER, self.target.fbo);
            gl.viewport(0, 0, hw, hh);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(self.u_res.as_ref(), hw as f32, hh as f32);
            gl.uniform_1_f32(self.u_radius.as_ref(), 0.0);
            gl.uniform_1_f32(self.u_time.as_ref(), t);
            gl.uniform_1_f32(self.u_mask.as_ref(), 0.0);
            gl.uniform_1_f32(self.u_energy.as_ref(), energy);
            for (u, c) in self.u_cols.iter().zip(pal) {
                gl.uniform_3_f32(u.as_ref(), c[0], c[1], c[2]);
            }
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            // 2) Ekrana büyüt (doğrusal süzgeç), köşeleri tam çözünürlükte kırp.
            gl.bind_framebuffer(glow::FRAMEBUFFER, prev);
            gl.viewport(vp.left_px, vp.from_bottom_px, w, h);
            if scissor {
                gl.enable(glow::SCISSOR_TEST);
            }
            gl.enable(glow::BLEND);
            gl.blend_func_separate(glow::ONE, glow::ONE_MINUS_SRC_ALPHA, glow::ONE_MINUS_DST_ALPHA, glow::ONE);
            gl.use_program(Some(self.blit));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.target.tex));
            gl.uniform_1_i32(self.u_blit_tex.as_ref(), 0);
            gl.uniform_2_f32(self.u_blit_res.as_ref(), w as f32, h as f32);
            gl.uniform_1_f32(self.u_blit_radius.as_ref(), radius);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }
}

// ---------------------------------------------------------------- mat cam

/// Ayrık Gauss bulanıklığı (9 dokunuş, doğrusal süzgeçle 5 okuma): `u_dir` yönünde.
const BLUR: &str = r#"
in vec2 v_uv;
out vec4 frag;
uniform sampler2D u_tex;
uniform vec2 u_dir;
void main() {
    vec4 c = texture(u_tex, v_uv) * 0.2270270270;
    c += texture(u_tex, v_uv + u_dir * 1.3846153846) * 0.3162162162;
    c += texture(u_tex, v_uv - u_dir * 1.3846153846) * 0.3162162162;
    c += texture(u_tex, v_uv + u_dir * 3.2307692308) * 0.0702702703;
    c += texture(u_tex, v_uv - u_dir * 3.2307692308) * 0.0702702703;
    frag = c;
}
"#;

/// Bulanık dokuyu cam olarak bindir. Malzeme:
/// - canlılık (doygunluk artışı) ve parlak arka planda ışık sıkıştırma (cam parlamaz);
/// - kenarda mercek kırılması: kenara yaklaştıkça arkadaki görüntü içe doğru bükülür, çok
///   hafif renk ayrışmasıyla (gerçek camın kalınlığı);
/// - üstten gelen ışık: üst kenarda parlak, altta sönük ince yansıma çizgisi ve içte üstten
///   aşağı solan hafif aydınlık;
/// - ince gren (degradelerde bantlaşma olmasın), yuvarlak köşeli maske.
const COMPOSITE: &str = r#"
in vec2 v_uv;
out vec4 frag;
uniform sampler2D u_tex;
uniform vec4 u_uv;
uniform vec2 u_size;
uniform float u_radius;
uniform vec4 u_tint;
float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}
vec3 sample_at(vec2 local) {
    return texture(u_tex, u_uv.xy + local * u_uv.zw).rgb;
}
void main() {
    vec2 p = v_uv * u_size;
    float d = rounded_box(p, u_size, u_radius);
    vec2 e = vec2(1.0, 0.0);
    vec2 g = vec2(rounded_box(p + e.xy, u_size, u_radius) - rounded_box(p - e.xy, u_size, u_radius),
                  rounded_box(p + e.yx, u_size, u_radius) - rounded_box(p - e.yx, u_size, u_radius));
    vec2 n = g / max(length(g), 1e-4);
    float band = 16.0 * (u_size.y / 72.0 + 0.5);
    float edge = clamp(1.0 + d / band, 0.0, 1.0);
    float bend = edge * edge * edge;
    vec2 off = -n * bend * band * 0.55 / u_size;
    vec3 c;
    c.r = sample_at(v_uv + off * 1.12).r;
    c.g = sample_at(v_uv + off).g;
    c.b = sample_at(v_uv + off * 0.88).b;
    float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
    c = mix(vec3(l), c, 1.6);
    c = c / (1.0 + l * 0.45) * 1.12;
    c = mix(c, u_tint.rgb, u_tint.a);
    float lightness = dot(u_tint.rgb, vec3(0.333));
    float up = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    c += vec3(mix(0.05, 0.03, lightness)) * smoothstep(0.35, 1.0, v_uv.y);
    c += vec3(0.05) * bend * (0.4 + 0.6 * up);
    float rim = 1.0 - smoothstep(0.0, 1.4, abs(d + 0.9));
    c += vec3(rim * mix(0.04, 0.42, up * up) * mix(1.0, 0.55, lightness));
    c -= vec3(rim * 0.06 * (1.0 - up));
    c += (hash(gl_FragCoord.xy) - 0.5) * 0.02;
    float a = 1.0 - smoothstep(-1.0, 0.5, d);
    frag = vec4(clamp(c, 0.0, 1.0) * a, a);
}
"#;

/// Bir hedef doku ve ona çizen çerçeve tamponu.
struct Target {
    tex: glow::Texture,
    fbo: Option<glow::Framebuffer>,
    size: [i32; 2],
}

impl Target {
    unsafe fn new(gl: &glow::Context, with_fbo: bool) -> Result<Self, String> {
        unsafe {
            let tex = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            for (p, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, p, v as i32);
            }
            let fbo = if with_fbo { Some(gl.create_framebuffer()?) } else { None };
            Ok(Self { tex, fbo, size: [0, 0] })
        }
    }

    /// Boyu değiştiyse dokuyu yeniden ayır (ve çerçeve tamponuna bağla).
    unsafe fn ensure(&mut self, gl: &glow::Context, w: i32, h: i32) {
        if self.size == [w, h] {
            return;
        }
        self.size = [w, h];
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.tex));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            if let Some(fbo) = self.fbo {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(self.tex), 0);
            }
        }
    }
}

struct Glass {
    blur: glow::Program,
    composite: glow::Program,
    vao: glow::VertexArray,
    u_blur_tex: Option<glow::UniformLocation>,
    u_blur_dir: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
    u_uv: Option<glow::UniformLocation>,
    u_size: Option<glow::UniformLocation>,
    u_radius: Option<glow::UniformLocation>,
    u_tint: Option<glow::UniformLocation>,
    capture: Target,
    a: Target,
    b: Target,
    /// Son bulanıklığın anı ve yeri: pencere arkadayken bulanıklık saniyede en çok 10 kez
    /// yenilenir, aradaki karelerde aynı bulanık doku yeniden bindirilir.
    last: Option<(std::time::Instant, [i32; 6])>,
}

impl Glass {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let blur = program(gl, VERTEX, BLUR)?;
            let composite = program(gl, VERTEX, &format!("{SDF}{COMPOSITE}"))?;
            Ok(Self {
                u_blur_tex: gl.get_uniform_location(blur, "u_tex"),
                u_blur_dir: gl.get_uniform_location(blur, "u_dir"),
                u_tex: gl.get_uniform_location(composite, "u_tex"),
                u_uv: gl.get_uniform_location(composite, "u_uv"),
                u_size: gl.get_uniform_location(composite, "u_size"),
                u_radius: gl.get_uniform_location(composite, "u_radius"),
                u_tint: gl.get_uniform_location(composite, "u_tint"),
                blur,
                composite,
                vao: gl.create_vertex_array()?,
                capture: Target::new(gl, false)?,
                a: Target::new(gl, true)?,
                b: Target::new(gl, true)?,
                last: None,
            })
        }
    }

    /// Bir bulanıklık geçişi: `src` dokusundan `dst` tamponuna, `dir` doku birimi yönünde.
    unsafe fn pass(&self, gl: &glow::Context, src: glow::Texture, dst: &Target, dir: [f32; 2]) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, dst.fbo);
            gl.viewport(0, 0, dst.size[0], dst.size[1]);
            gl.use_program(Some(self.blur));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(src));
            gl.uniform_1_i32(self.u_blur_tex.as_ref(), 0);
            gl.uniform_2_f32(self.u_blur_dir.as_ref(), dir[0], dir[1]);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    unsafe fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, radius: f32, tint: [f32; 4], strength: f32, refresh: f32) {
        let vp = info.viewport_in_pixels();
        let [sw, sh] = info.screen_size_px.map(|v| v as i32);
        // Kenarda kararma olmasın diye çevresiyle birlikte kopyalanır.
        let margin = (28.0 * info.pixels_per_point) as i32;
        let x0 = (vp.left_px - margin).max(0);
        let y0 = (vp.from_bottom_px - margin).max(0);
        let x1 = (vp.left_px + vp.width_px + margin).min(sw);
        let y1 = (vp.from_bottom_px + vp.height_px + margin).min(sh);
        let (cw, ch) = (x1 - x0, y1 - y0);
        if cw <= 4 || ch <= 4 || vp.width_px <= 0 || vp.height_px <= 0 {
            return;
        }
        // Güç arttıkça daha küçük boyda bulanıklaşır (daha geniş yarıçap, daha ucuz).
        let down = if strength > 0.66 { 6 } else if strength > 0.33 { 4 } else { 3 };
        let (dw, dh) = ((cw / down).max(2), (ch / down).max(2));
        let geom = [x0, y0, cw, ch, dw, dh];
        let reuse = refresh > 0.0 && self.last.is_some_and(|(at, g)| g == geom && at.elapsed().as_secs_f32() < refresh);
        unsafe {
            let prev = gl.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            if !reuse {
            self.last = Some((std::time::Instant::now(), geom));
            // 1) Arkadaki çerçeveyi kopyala (o ana dek çizilmiş içerik).
            self.capture.ensure(gl, cw, ch);
            gl.bind_framebuffer(glow::FRAMEBUFFER, prev);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.capture.tex));
            gl.copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, x0, y0, cw, ch);
            // 2) Küçült + yatay/dikey Gauss, iki tur (ikinci tur iki kat geniş).
            self.a.ensure(gl, dw, dh);
            self.b.ensure(gl, dw, dh);
            gl.bind_vertex_array(Some(self.vao));
            let tx = 1.0 / cw as f32;
            self.pass(gl, self.capture.tex, &self.a, [tx * down as f32 * 0.5, 0.0]);
            let (ux, uy) = (1.0 / dw as f32, 1.0 / dh as f32);
            self.pass(gl, self.a.tex, &self.b, [0.0, uy]);
            self.pass(gl, self.b.tex, &self.a, [ux * 2.0, 0.0]);
            self.pass(gl, self.a.tex, &self.b, [0.0, uy * 2.0]);
            }
            // 3) Cam olarak geri çiz.
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_framebuffer(glow::FRAMEBUFFER, prev);
            gl.viewport(vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px);
            gl.enable(glow::BLEND);
            gl.blend_func_separate(glow::ONE, glow::ONE_MINUS_SRC_ALPHA, glow::ONE_MINUS_DST_ALPHA, glow::ONE);
            gl.use_program(Some(self.composite));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.b.tex));
            gl.uniform_1_i32(self.u_tex.as_ref(), 0);
            let uv = [(vp.left_px - x0) as f32 / cw as f32, (vp.from_bottom_px - y0) as f32 / ch as f32, vp.width_px as f32 / cw as f32, vp.height_px as f32 / ch as f32];
            gl.uniform_4_f32(self.u_uv.as_ref(), uv[0], uv[1], uv[2], uv[3]);
            gl.uniform_2_f32(self.u_size.as_ref(), vp.width_px as f32, vp.height_px as f32);
            gl.uniform_1_f32(self.u_radius.as_ref(), radius);
            gl.uniform_4_f32(self.u_tint.as_ref(), tint[0], tint[1], tint[2], tint[3]);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }
}
