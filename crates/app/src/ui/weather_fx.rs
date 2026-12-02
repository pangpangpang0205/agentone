use gpui_kit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// 轻量级确定性伪随机数生成器（xorshift64*，零外部依赖）。
#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(0x9e37_79b9_7f4a_7c15))
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// 返回 `[0.0, 1.0)` 均匀分布浮点数。
    fn f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
}

/// 单条细雨丝（使用归一化窗口坐标，窗口缩放时自适应）。
#[derive(Clone, Copy)]
struct Raindrop {
    /// 归一化坐标 `[0.0, 1.0]`
    nx: f32,
    ny: f32,
    /// 像素级垂直下落速度（px/s）
    speed_y: f32,
    /// 斜向漂移比（dx / dy，负值表示右上向左下微斜）
    slant: f32,
    /// 像素级雨丝长度
    length: f32,
    /// 线宽（px）
    width: f32,
    /// 基础透明度（低不透明度保证绝不干扰文字阅读）
    alpha: f32,
    /// 偏青白或偏冷蓝
    tint_hex: u32,
}

/// 单颗流星（从右上方斜向划过，带渐隐拖尾与头部光晕）。
#[derive(Clone, Copy)]
struct Meteor {
    /// 归一化当前头部位置
    nx: f32,
    ny: f32,
    /// 速度（px/s）
    vx: f32,
    vy: f32,
    /// 拖尾长度（px）
    length: f32,
    /// 已存活时间与总寿命（秒）
    age: f32,
    lifetime: f32,
    /// 主色（电光青或星辉紫白）
    tail_hex: u32,
    /// 亮度系数
    brightness: f32,
}

/// 传递给 GPUI Canvas 绘制的只读帧快照。
#[derive(Clone)]
struct WeatherFrame {
    raindrops: Vec<Raindrop>,
    meteors: Vec<Meteor>,
}

/// 全局非阻塞氛围天气叠加层：细雨与流星。
///
/// 作为独立 GPUI Entity 局部重绘（约 30fps），窗口失焦时自动降频暂停，不触发根视图重建。
pub struct WeatherFxView {
    rng: Rng,
    raindrops: Vec<Raindrop>,
    meteors: Vec<Meteor>,
    next_meteor_in: f32,
    last_tick: Instant,
    window_active: Arc<AtomicBool>,
}

impl WeatherFxView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut rng = Rng::new(0xA6E7_01E5_2026_1202);
        let mut raindrops = Vec::with_capacity(46);
        for i in 0..46 {
            let layer = if i < 18 {
                0 // 远景细雨
            } else if i < 36 {
                1 // 中景雨丝
            } else {
                2 // 近景雨丝
            };
            raindrops.push(spawn_raindrop(&mut rng, layer, true));
        }

        let window_active = Arc::new(AtomicBool::new(true));
        let active_bg = Arc::clone(&window_active);

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
            let is_active = active_bg.load(Ordering::Relaxed);
            let wait = if is_active {
                Duration::from_millis(33)
            } else {
                Duration::from_millis(250)
            };
            cx.background_executor().timer(wait).await;
            if !active_bg.load(Ordering::Relaxed) {
                continue;
            }
            let res = this.update(cx, |view, cx| {
                view.step();
                cx.notify();
            });
            if res.is_err() {
                break;
            }
        })
        .detach();

        Self {
            rng,
            raindrops,
            meteors: Vec::with_capacity(3),
            next_meteor_in: 1.8,
            last_tick: Instant::now(),
            window_active,
        }
    }

    fn step(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_tick = now;

        // 假定参考视口尺寸用于归一化步进（绘制时按实际 bounds 渲染）
        const REF_W: f32 = 1360.0;
        const REF_H: f32 = 860.0;

        // 1. 推进雨滴
        for drop in &mut self.raindrops {
            let dy_n = (drop.speed_y * dt) / REF_H;
            let dx_n = (drop.speed_y * drop.slant * dt) / REF_W;
            drop.ny += dy_n;
            drop.nx += dx_n;

            if drop.ny > 1.08 || drop.nx < -0.06 {
                drop.ny = self.rng.range(-0.14, -0.02);
                drop.nx = self.rng.range(0.0, 1.18);
            }
        }

        // 2. 推进与生成流星
        self.next_meteor_in -= dt;
        if self.next_meteor_in <= 0.0 && self.meteors.len() < 2 {
            self.meteors.push(spawn_meteor(&mut self.rng));
            self.next_meteor_in = self.rng.range(4.2, 8.8);
        }
        for m in &mut self.meteors {
            m.age += dt;
            m.nx += (m.vx * dt) / REF_W;
            m.ny += (m.vy * dt) / REF_H;
        }
        self.meteors.retain(|m| m.age < m.lifetime);
    }

    fn snapshot(&self) -> WeatherFrame {
        WeatherFrame {
            raindrops: self.raindrops.clone(),
            meteors: self.meteors.clone(),
        }
    }
}

fn spawn_raindrop(rng: &mut Rng, layer: u8, scatter_y: bool) -> Raindrop {
    let (speed_y, length, width, alpha, tint_hex) = match layer {
        0 => (
            rng.range(260.0, 360.0),
            rng.range(20.0, 36.0),
            0.85,
            rng.range(0.055, 0.095),
            0x9db4de,
        ),
        1 => (
            rng.range(400.0, 560.0),
            rng.range(38.0, 62.0),
            1.05,
            rng.range(0.095, 0.155),
            0xbfd4f7,
        ),
        _ => (
            rng.range(600.0, 820.0),
            rng.range(64.0, 96.0),
            1.25,
            rng.range(0.145, 0.225),
            0xd8e8ff,
        ),
    };
    Raindrop {
        nx: rng.range(-0.04, 1.14),
        ny: if scatter_y {
            rng.range(-0.1, 1.05)
        } else {
            rng.range(-0.14, -0.02)
        },
        speed_y,
        slant: rng.range(-0.24, -0.17),
        length,
        width,
        alpha,
        tint_hex,
    }
}

fn spawn_meteor(rng: &mut Rng) -> Meteor {
    // 从中上方右侧向左下方高速划过（约 26°~39° 俯角）
    let speed = rng.range(720.0, 1080.0);
    let angle_rad = rng.range(0.46, 0.68);
    let vx = -speed * angle_rad.cos();
    let vy = speed * angle_rad.sin();
    let tail_hex = if rng.f32() < 0.65 {
        0x7dd3fc // 冰青色流星尾迹
    } else {
        0xc4b5fd // 淡紫银流星尾迹
    };
    Meteor {
        nx: rng.range(0.32, 1.06),
        ny: rng.range(0.02, 0.34),
        vx,
        vy,
        length: rng.range(120.0, 210.0),
        age: 0.0,
        lifetime: rng.range(0.75, 1.25),
        tail_hex,
        brightness: rng.range(0.78, 1.0),
    }
}

impl Render for WeatherFxView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let is_active = window.is_window_active();
        let was_active = self.window_active.swap(is_active, Ordering::Relaxed);
        if is_active && !was_active {
            // 从失焦恢复时重置计时基准，避免粒子瞬移
            self.last_tick = Instant::now();
        }

        let frame = self.snapshot();

        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .child(
                canvas(
                    move |_bounds, _window, _cx| frame.clone(),
                    move |bounds, frame, window, _cx| {
                        let ox: f32 = bounds.origin.x.into();
                        let oy: f32 = bounds.origin.y.into();
                        let w: f32 = bounds.size.width.into();
                        let h: f32 = bounds.size.height.into();
                        if w <= 1.0 || h <= 1.0 {
                            return;
                        }

                        // 1. 细雨滴（两段渐隐描边：尾端极淡 -> 尖端清晰，还原斜雨质感）
                        for drop in &frame.raindrops {
                            let head_x = ox + drop.nx * w;
                            let head_y = oy + drop.ny * h;
                            let tail_x = head_x - drop.length * drop.slant;
                            let tail_y = head_y - drop.length;

                            if head_y < oy - 4.0 || tail_y > oy + h + 4.0 {
                                continue;
                            }

                            let mid_x = (tail_x + head_x) * 0.5;
                            let mid_y = (tail_y + head_y) * 0.5;

                            // 上半段（柔淡尾迹）
                            let mut tail_col: Hsla = rgb(drop.tint_hex).into();
                            tail_col.a = drop.alpha * 0.42;
                            let mut p_tail = PathBuilder::stroke(px(drop.width * 0.85));
                            p_tail.move_to(point(px(tail_x), px(tail_y)));
                            p_tail.line_to(point(px(mid_x), px(mid_y)));
                            if let Ok(path) = p_tail.build() {
                                window.paint_path(path, tail_col);
                            }

                            // 下半段（略亮雨尖）
                            let mut head_col: Hsla = rgb(drop.tint_hex).into();
                            head_col.a = drop.alpha;
                            let mut p_head = PathBuilder::stroke(px(drop.width));
                            p_head.move_to(point(px(mid_x), px(mid_y)));
                            p_head.line_to(point(px(head_x), px(head_y)));
                            if let Ok(path) = p_head.build() {
                                window.paint_path(path, head_col);
                            }
                        }

                        // 2. 流星（分段渐隐光尾 + 头部冷白青星芒）
                        for m in &frame.meteors {
                            let progress = (m.age / m.lifetime).clamp(0.0, 1.0);
                            let env = if progress < 0.18 {
                                progress / 0.18
                            } else if progress > 0.68 {
                                (1.0 - progress) / 0.32
                            } else {
                                1.0
                            }
                            .clamp(0.0, 1.0)
                                * m.brightness;
                            if env <= 0.01 {
                                continue;
                            }

                            let speed = (m.vx * m.vx + m.vy * m.vy).sqrt().max(1.0);
                            let dir_x = m.vx / speed;
                            let dir_y = m.vy / speed;

                            let head_x = ox + m.nx * w;
                            let head_y = oy + m.ny * h;
                            let cur_len = m.length * (0.55 + 0.45 * env);

                            // 8 段渐隐尾迹（从尾端透明过渡到头部亮白）
                            let segs = 8usize;
                            for i in 0..segs {
                                let t0 = i as f32 / segs as f32;
                                let t1 = (i + 1) as f32 / segs as f32;
                                let x0 = head_x - dir_x * cur_len * (1.0 - t0);
                                let y0 = head_y - dir_y * cur_len * (1.0 - t0);
                                let x1 = head_x - dir_x * cur_len * (1.0 - t1);
                                let y1 = head_y - dir_y * cur_len * (1.0 - t1);

                                let weight = t1 * t1;
                                let mut seg_col: Hsla = if t1 > 0.78 {
                                    rgb(0xf0f9ff).into()
                                } else {
                                    rgb(m.tail_hex).into()
                                };
                                seg_col.a = (0.68 * weight * env).clamp(0.0, 0.85);

                                let stroke_w = 0.7 + 1.35 * weight;
                                let mut p = PathBuilder::stroke(px(stroke_w));
                                p.move_to(point(px(x0), px(y0)));
                                p.line_to(point(px(x1), px(y1)));
                                if let Ok(path) = p.build() {
                                    window.paint_path(path, seg_col);
                                }
                            }

                            // 头部柔和外光晕
                            let halo_r = 7.5;
                            let mut halo_col: Hsla = rgb(m.tail_hex).into();
                            halo_col.a = 0.24 * env;
                            window.paint_quad(
                                fill(
                                    Bounds::new(
                                        point(px(head_x - halo_r), px(head_y - halo_r)),
                                        size(px(halo_r * 2.0), px(halo_r * 2.0)),
                                    ),
                                    halo_col,
                                )
                                .corner_radii(px(halo_r)),
                            );

                            // 头部高光星核
                            let core_r = 2.2;
                            let mut core_col: Hsla = rgb(0xffffff).into();
                            core_col.a = 0.92 * env;
                            window.paint_quad(
                                fill(
                                    Bounds::new(
                                        point(px(head_x - core_r), px(head_y - core_r)),
                                        size(px(core_r * 2.0), px(core_r * 2.0)),
                                    ),
                                    core_col,
                                )
                                .corner_radii(px(core_r)),
                            );
                        }
                    },
                )
                .size_full(),
            )
    }
}
