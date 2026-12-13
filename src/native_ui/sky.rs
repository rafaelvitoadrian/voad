//! Static environment map. Only the dialog refracts it, never the text.
use eframe::{
    egui::{self, *},
    egui_glow,
    glow::{self, HasContext},
};
use std::sync::{Arc, Mutex, mpsc};

#[derive(Default)]
pub(super) struct Sky {
    pending: Option<mpsc::Receiver<ColorImage>>,
    texture: Option<TextureHandle>,
    attempted: bool,
    lens: Arc<Mutex<Lens>>,
}

#[derive(Default)]
enum Lens {
    #[default]
    New,
    Ready(glow::Program, glow::VertexArray),
    Off,
}

impl Sky {
    pub fn show(&mut self, ui: &Ui, panel: Rect, dark: bool, radius: u8, tint: Color32) {
        let screen = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(screen, 0, tint);
        if !self.attempted {
            self.attempted = true;
            let ctx = ui.ctx().clone();
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            std::thread::spawn(move || {
                if let Ok(image) =
                    image::load_from_memory(include_bytes!("../../assets/sky/horizons.png"))
                {
                    let rgba = image.into_rgba8();
                    let _ = tx.send(ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as _, rgba.height() as _],
                        rgba.as_raw(),
                    ));
                }
                ctx.request_repaint();
            });
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(img) => {
                    self.texture = Some(ui.ctx().load_texture(
                        "voad-horizons",
                        img,
                        TextureOptions::LINEAR,
                    ));
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let uv = if dark {
            Rect::from_min_max(pos2(0., 0.502), pos2(1., 1.))
        } else {
            Rect::from_min_max(Pos2::ZERO, pos2(1., 0.498))
        };
        if let Some(tex) = &self.texture {
            painter.image(tex.id(), screen, uv, Color32::WHITE);
            if !dark {
                painter.rect_filled(screen, 0, Color32::from_white_alpha(52));
            }
        }
        let shadow = egui::epaint::Shadow {
            offset: [0, 14],
            blur: 52,
            spread: 0,
            color: Color32::from_black_alpha(if dark { 86 } else { 36 }),
        };
        painter.add(shadow.as_shape(panel, radius));
        painter.rect_filled(panel, radius, tint);
        let Some(texture) = self.texture.as_ref().map(|t| t.id()) else {
            return;
        };
        if std::env::var_os("VOAD_DISABLE_GLASS").is_some() {
            return;
        }
        let lens = self.lens.clone();
        let offset = panel.min - screen.min;
        let callback = egui_glow::CallbackFn::new(move |_, renderer| {
            let Some(texture) = renderer.texture(texture) else {
                return;
            };
            let Ok(mut lens) = lens.lock() else { return };
            let gl = renderer.gl();
            if matches!(*lens, Lens::New) {
                *lens = match compile(gl) {
                    Ok(lens) => lens,
                    Err(err) => {
                        tracing::warn!("Glass disabled: {err}");
                        Lens::Off
                    }
                };
            }
            let Lens::Ready(program, vao) = *lens else {
                return;
            };
            // The painter owns this current context and resets its state after the callback.
            unsafe {
                gl.use_program(Some(program));
                gl.bind_vertex_array(Some(vao));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.uniform_1_i32(gl.get_uniform_location(program, "sky").as_ref(), 0);
                gl.uniform_4_f32(
                    gl.get_uniform_location(program, "panel").as_ref(),
                    offset.x,
                    offset.y,
                    panel.width(),
                    panel.height(),
                );
                gl.uniform_4_f32(
                    gl.get_uniform_location(program, "view").as_ref(),
                    screen.width(),
                    screen.height(),
                    radius as f32,
                    uv.min.y,
                );
                gl.uniform_3_f32(
                    gl.get_uniform_location(program, "tint").as_ref(),
                    tint.r() as f32 / 255.,
                    tint.g() as f32 / 255.,
                    tint.b() as f32 / 255.,
                );
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                gl.bind_vertex_array(None);
                gl.use_program(None);
            }
        });
        painter.add(PaintCallback {
            rect: panel,
            callback: Arc::new(callback),
        });
    }

    pub fn destroy(&self, gl: &glow::Context) {
        if let Ok(mut lens) = self.lens.lock()
            && let Lens::Ready(program, vao) = std::mem::replace(&mut *lens, Lens::Off)
        {
            // Called by eframe on_exit on the owning GL context.
            unsafe {
                gl.delete_vertex_array(vao);
                gl.delete_program(program);
            }
        }
    }
}

fn compile(gl: &glow::Context) -> Result<Lens, String> {
    let vertex = r#"#version 330 core
out vec2 uv;
void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    uv = vec2(p.x,1.-p.y);
    gl_Position = vec4(p*2.-1.,0.,1.);
}"#;
    // All objects are created on the renderer thread with a current GL context.
    unsafe {
        let program = gl.create_program()?;
        let result = (|| {
            for (kind, src) in [
                (glow::VERTEX_SHADER, vertex),
                (glow::FRAGMENT_SHADER, include_str!("sky.frag")),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, src);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let err = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    return Err(err);
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            Ok(Lens::Ready(program, gl.create_vertex_array()?))
        })();
        if result.is_err() {
            gl.delete_program(program);
        }
        result
    }
}
