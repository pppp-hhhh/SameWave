//! 正在播放页的真实封面加载。
//!
//! 平台返回的封面 URL 常带防盗链和短时效参数，这里统一由桌面端下载、
//! 解码、提取主色，并预先生成带轻微旋转的展示图。加载失败时保留渐变
//! 占位封面，不把不存在的图片当成真实封面显示。

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use base64::Engine as _;
use gpui_kit::RenderImage;
use image::imageops::FilterType;
use image::{Frame, Rgba, RgbaImage};

const CACHE_LIMIT: usize = 24;
const ARTWORK_SIZE: u32 = 500;
const CANVAS_SIZE: u32 = 600;
const VINYL_ART_SIZE: u32 = 360;
const ROTATION_DEGREES: f32 = 5.5;
const THUMB_SIZE: u32 = 320;
const THUMB_CACHE_LIMIT: usize = 160;
const THUMB_CONCURRENCY: usize = 12;

/// 列表封面共享缓存。
///
/// 页面渲染时只做哈希查找；缺失的 URL 进入队列，由主窗口 ticker 异步下载。
/// 这样虚拟列表只有可见行会触发请求，滚动到新位置时再按需补图。
#[derive(Clone, Default)]
pub struct CoverStore {
    images: Arc<Mutex<HashMap<String, Arc<RenderImage>>>>,
    requests: Arc<Mutex<CoverRequests>>,
}

#[derive(Default)]
struct CoverRequests {
    seen: HashSet<String>,
    queue: VecDeque<String>,
}

impl CoverStore {
    pub fn image(&self, url: Option<&str>) -> Option<Arc<RenderImage>> {
        let url = url.map(str::trim).filter(|url| !url.is_empty())?;
        let mut images = self.images.lock().ok()?;
        let image = images.remove(url)?;
        // 重新插入到末尾，维持按使用时间排序的 LRU 顺序。
        images.insert(url.to_string(), Arc::clone(&image));
        Some(image)
    }

    pub fn request(&self, url: Option<&str>) {
        let Some(url) = url
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_string)
        else {
            return;
        };
        if self
            .images
            .lock()
            .map(|images| images.contains_key(&url))
            .unwrap_or(false)
        {
            return;
        }
        if let Ok(mut requests) = self.requests.lock() {
            if requests.seen.insert(url.clone()) {
                requests.queue.push_back(url);
            }
        }
    }

    /// 取出当前排队的全部请求。
    ///
    /// 并发上限由下载端的信号量控制，这里不必再限流；一次只取少量会让
    /// 一屏封面分好几轮 ticker 才发得出去。
    fn take_requests(&self) -> Vec<String> {
        let Ok(mut requests) = self.requests.lock() else {
            return Vec::new();
        };
        requests.queue.drain(..).collect()
    }

    fn insert(&self, url: String, image: Arc<RenderImage>) {
        if let Ok(mut images) = self.images.lock() {
            if images.len() >= THUMB_CACHE_LIMIT {
                if let Some(key) = images.keys().next().cloned() {
                    images.remove(&key);
                }
            }
            images.insert(url, image);
        }
    }
}

pub fn covers() -> CoverStore {
    static STORE: OnceLock<CoverStore> = OnceLock::new();
    STORE.get_or_init(CoverStore::default).clone()
}

/// 受大小预算约束的磁盘缓存目录。
///
/// 封面和音频共用同一套回收逻辑：写入后如果总量超过预算，
/// 就按修改时间从旧到新删除。
pub struct DiskCache {
    dir: PathBuf,
    budget_bytes: u64,
}

impl DiskCache {
    pub fn new(dir: PathBuf, budget_mb: u64) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        Self {
            dir,
            budget_bytes: budget_mb.saturating_mul(1024 * 1024),
        }
    }

    /// 按预算回收目录里的旧文件。
    pub fn prune(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                if !meta.is_file() {
                    return None;
                }
                Some((meta.modified().ok()?, meta.len(), entry.path()))
            })
            .collect();
        let mut total: u64 = files.iter().map(|(_, len, _)| *len).sum();
        if total <= self.budget_bytes {
            return;
        }
        files.sort_by_key(|(modified, _, _)| *modified);
        for (_, len, path) in files {
            if total <= self.budget_bytes {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
            }
        }
    }

    fn path_for(&self, url: &str) -> PathBuf {
        use md5::{Digest, Md5};
        let digest = Md5::digest(url.as_bytes());
        self.dir.join(format!("{digest:x}.raw"))
    }

    /// 读出缓存的缩略图；文件损坏或尺寸不符时当作未命中。
    pub fn load(&self, url: &str, size: u32) -> Option<Arc<RenderImage>> {
        let bytes = std::fs::read(self.path_for(url)).ok()?;
        let expected = (size as usize) * (size as usize) * 4;
        if bytes.len() != expected {
            return None;
        }
        let frames = vec![Frame::new(RgbaImage::from_raw(size, size, bytes)?)];
        Some(Arc::new(RenderImage::new(frames)))
    }

    /// 写入缩略图并回收超额的旧文件。
    pub fn store(&self, url: &str, image: &RenderImage) {
        let Some(bytes) = image.as_bytes(0) else {
            return;
        };
        if std::fs::write(self.path_for(url), bytes).is_ok() {
            self.prune();
        }
    }
}

#[derive(Clone)]
pub struct ArtworkLoader {
    client: reqwest::Client,
    cache: Arc<std::sync::Mutex<HashMap<String, CachedArtwork>>>,
    covers: CoverStore,
    disk: Option<Arc<DiskCache>>,
    semaphore: Arc<tokio::sync::Semaphore>,
}

#[derive(Clone)]
pub struct CachedArtwork {
    pub image: Arc<RenderImage>,
    pub vinyl: Option<Arc<[u8]>>,
    pub color: u32,
}

impl Default for ArtworkLoader {
    fn default() -> Self {
        let client = reqwest::Client::builder()
            .user_agent("SameWave/0.1 (desktop cover loader)")
            .timeout(Duration::from_secs(20))
            .build()
            .expect("创建封面 HTTP 客户端失败");
        Self {
            client,
            cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
            covers: covers(),
            disk: None,
            semaphore: Arc::new(tokio::sync::Semaphore::new(THUMB_CONCURRENCY)),
        }
    }
}

impl ArtworkLoader {
    /// 接上磁盘缓存；之后缩略图优先从本地读取。
    pub fn with_disk_cache(mut self, disk: DiskCache) -> Self {
        self.disk = Some(Arc::new(disk));
        self
    }

    pub async fn load(&self, url: &str) -> Result<CachedArtwork, String> {
        if let Some(cached) = self
            .cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(url).cloned())
        {
            return Ok(cached);
        }

        let mut request = self.client.get(url);
        if let Some(referer) = referer_for(url) {
            request = request.header(reqwest::header::REFERER, referer);
        }
        let response = request
            .send()
            .await
            .map_err(|error| format!("封面请求失败: {error}"))?;
        if !response.status().is_success() {
            return Err(format!("封面请求失败: HTTP {}", response.status()));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|error| format!("读取封面响应失败: {error}"))?;
        let source = image::load_from_memory(&bytes)
            .map_err(|error| format!("封面图片解码失败: {error}"))?;
        let color = dominant_color(&source.to_rgba8());
        let image = Arc::new(RenderImage::new(vec![Frame::new(render_cover(&source))]));
        let vinyl = render_vinyl_svg(&source).ok().map(Arc::from);
        let artwork = CachedArtwork {
            image,
            vinyl,
            color,
        };
        if let Ok(mut cache) = self.cache.lock() {
            if cache.len() >= CACHE_LIMIT {
                if let Some(key) = cache.keys().next().cloned() {
                    cache.remove(&key);
                }
            }
            cache.insert(url.to_string(), artwork.clone());
        }
        Ok(artwork)
    }

    /// 下载并缓存列表缩略图。
    ///
    /// 与正在播放页的大图不同，这里不做旋转和阴影，只输出正方形图片；
    /// 失败时由调用方继续显示渐变占位。
    pub async fn load_thumb(&self, url: &str) -> Result<Arc<RenderImage>, String> {
        if let Some(image) = self.covers.image(Some(url)) {
            return Ok(image);
        }
        if let Some(disk) = &self.disk {
            if let Some(image) = disk.load(url, THUMB_SIZE) {
                self.covers.insert(url.to_string(), Arc::clone(&image));
                return Ok(image);
            }
        }
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|error| format!("封面并发控制失败: {error}"))?;
        if let Some(image) = self.covers.image(Some(url)) {
            return Ok(image);
        }

        let mut request = self.client.get(url);
        if let Some(referer) = referer_for(url) {
            request = request.header(reqwest::header::REFERER, referer);
        }
        let response = request
            .send()
            .await
            .map_err(|error| format!("封面请求失败: {error}"))?;
        if !response.status().is_success() {
            return Err(format!("封面请求失败: HTTP {}", response.status()));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|error| format!("读取封面响应失败: {error}"))?;
        // 解码与缩放是 CPU 密集操作，放到阻塞线程池，避免占住 tokio 工作线程
        // 拖慢同一批其他封面的下载。
        let image = tokio::task::spawn_blocking(move || {
            let source = image::load_from_memory(&bytes)
                .map_err(|error| format!("封面图片解码失败: {error}"))?;
            Ok::<_, String>(Arc::new(RenderImage::new(vec![Frame::new(render_thumb(
                &source,
            ))])))
        })
        .await
        .map_err(|error| format!("封面解码任务异常: {error}"))??;
        if let Some(disk) = &self.disk {
            disk.store(url, &image);
        }
        self.covers.insert(url.to_string(), Arc::clone(&image));
        Ok(image)
    }

    pub fn take_cover_requests(&self) -> Vec<String> {
        self.covers.take_requests()
    }
}

fn referer_for(url: &str) -> Option<&'static str> {
    if url.contains("y.qq.com") || url.contains("qqmusic.qq.com") {
        Some("https://y.qq.com/")
    } else if url.contains("kugou.com") {
        Some("https://www.kugou.com/")
    } else if url.contains("music.126.net") || url.contains("music.163.com") {
        Some("https://music.163.com/")
    } else {
        None
    }
}

fn render_cover(source: &image::DynamicImage) -> RgbaImage {
    let cover = source
        .resize_to_fill(ARTWORK_SIZE, ARTWORK_SIZE, FilterType::Lanczos3)
        .to_rgba8();
    let angle = ROTATION_DEGREES.to_radians();
    let mut shadow = RgbaImage::new(CANVAS_SIZE, CANVAS_SIZE);
    draw_rotated(
        &mut shadow,
        &solid_cover(Rgba([0, 0, 0, 115])),
        angle,
        10.,
        14.,
    );
    let shadow = image::imageops::blur(&shadow, 13.);

    let mut canvas = shadow;
    let rotated = rotate_cover(&cover, angle);
    image::imageops::overlay(&mut canvas, &rotated, 0, 0);
    for pixel in canvas.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    canvas
}

fn render_thumb(source: &image::DynamicImage) -> RgbaImage {
    // 缩略图只有 320px：Lanczos3 的代价远高于收益，Triangle 足够且快得多。
    let mut thumb = source
        .resize_to_fill(THUMB_SIZE, THUMB_SIZE, FilterType::Triangle)
        .to_rgba8();
    for pixel in thumb.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    thumb
}

/// 生成右侧黑胶唱片 SVG。
///
/// 唱片本体与封面标签放进同一个 SVG，由 GPUI 对整个 SVG 做绕中心旋转，
/// 不需要逐帧重绘位图。封面以 PNG data URI 内嵌，失败时返回错误，调用方
/// 继续使用渐变占位。
fn render_vinyl_svg(source: &image::DynamicImage) -> Result<Vec<u8>, String> {
    let art = source
        .resize_to_fill(VINYL_ART_SIZE, VINYL_ART_SIZE, FilterType::Lanczos3)
        .to_rgba8();
    let mut png = Cursor::new(Vec::new());
    art.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|error| format!("黑胶封面编码失败: {error}"))?;
    let art = base64::engine::general_purpose::STANDARD.encode(png.into_inner());

    let mut grooves = String::new();
    for index in 0..18 {
        let radius = 274 - index * 9;
        grooves.push_str(&format!(
            r##"<circle cx="300" cy="300" r="{radius}" fill="none" stroke="#ffffff" stroke-opacity="0.045" stroke-width="1"/>"##
        ));
    }

    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 600">
<defs>
  <radialGradient id="disc" cx="42%" cy="36%" r="76%">
    <stop offset="0" stop-color="#303033"/>
    <stop offset="0.55" stop-color="#111113"/>
    <stop offset="1" stop-color="#030304"/>
  </radialGradient>
  <radialGradient id="labelMatte" cx="50%" cy="50%" r="50%">
    <stop offset="0.82" stop-color="#000000" stop-opacity="0"/>
    <stop offset="1" stop-color="#000000" stop-opacity="0.42"/>
  </radialGradient>
  <clipPath id="labelClip"><circle cx="300" cy="300" r="104"/></clipPath>
</defs>
<circle cx="300" cy="300" r="290" fill="url(#disc)"/>
{grooves}
<path d="M300 18 A282 282 0 0 1 492 84 L300 300 Z" fill="#ffffff" fill-opacity="0.035"/>
<path d="M300 582 A282 282 0 0 1 108 516 L300 300 Z" fill="#ffffff" fill-opacity="0.02"/>
<circle cx="300" cy="300" r="112" fill="#080809"/>
<image x="196" y="196" width="208" height="208" preserveAspectRatio="xMidYMid slice" clip-path="url(#labelClip)" href="data:image/png;base64,{art}"/>
<circle cx="300" cy="300" r="104" fill="url(#labelMatte)"/>
<circle cx="300" cy="300" r="110" fill="none" stroke="#ffffff" stroke-opacity="0.16" stroke-width="2"/>
<circle cx="300" cy="300" r="6" fill="#030304"/>
<circle cx="300" cy="300" r="2.2" fill="#c9b184" fill-opacity="0.85"/>
<circle cx="300" cy="300" r="287" fill="none" stroke="#ffffff" stroke-opacity="0.07" stroke-width="2"/>
</svg>"##
    );
    Ok(svg.into_bytes())
}

fn solid_cover(color: Rgba<u8>) -> RgbaImage {
    RgbaImage::from_pixel(ARTWORK_SIZE, ARTWORK_SIZE, color)
}

fn rotate_cover(cover: &RgbaImage, angle: f32) -> RgbaImage {
    let mut canvas = RgbaImage::new(CANVAS_SIZE, CANVAS_SIZE);
    draw_rotated(&mut canvas, cover, angle, 0., 0.);
    canvas
}

fn draw_rotated(
    canvas: &mut RgbaImage,
    source: &RgbaImage,
    angle: f32,
    offset_x: f32,
    offset_y: f32,
) {
    let (sin, cos) = angle.sin_cos();
    let source_center = ARTWORK_SIZE as f32 / 2.;
    let canvas_center = CANVAS_SIZE as f32 / 2.;
    let source_width = source.width() as f32;
    let source_height = source.height() as f32;

    for y in 0..CANVAS_SIZE {
        for x in 0..CANVAS_SIZE {
            let dx = x as f32 + 0.5 - canvas_center - offset_x;
            let dy = y as f32 + 0.5 - canvas_center - offset_y;
            let sx = cos * dx + sin * dy + source_center;
            let sy = -sin * dx + cos * dy + source_center;
            if sx < 0. || sy < 0. || sx >= source_width || sy >= source_height {
                continue;
            }
            let pixel = sample_bilinear(source, sx, sy);
            let destination = canvas.get_pixel_mut(x, y);
            blend(destination, pixel);
        }
    }
}

fn sample_bilinear(source: &RgbaImage, x: f32, y: f32) -> Rgba<u8> {
    let x0 = x.floor().clamp(0., source.width().saturating_sub(1) as f32) as u32;
    let y0 = y
        .floor()
        .clamp(0., source.height().saturating_sub(1) as f32) as u32;
    let x1 = (x0 + 1).min(source.width().saturating_sub(1));
    let y1 = (y0 + 1).min(source.height().saturating_sub(1));
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let p00 = source.get_pixel(x0, y0).0;
    let p10 = source.get_pixel(x1, y0).0;
    let p01 = source.get_pixel(x0, y1).0;
    let p11 = source.get_pixel(x1, y1).0;
    let mix = |a: u8, b: u8, t: f32| a as f32 + (b as f32 - a as f32) * t;
    let vertical = |index: usize| {
        let top = mix(p00[index], p10[index], tx);
        let bottom = mix(p01[index], p11[index], tx);
        top + (bottom - top) * ty
    };
    Rgba([
        vertical(0).round() as u8,
        vertical(1).round() as u8,
        vertical(2).round() as u8,
        vertical(3).round() as u8,
    ])
}

fn blend(destination: &mut Rgba<u8>, source: Rgba<u8>) {
    let alpha = source[3] as f32 / 255.;
    if alpha <= 0. {
        return;
    }
    for channel in 0..3 {
        destination[channel] = (source[channel] as f32 * alpha
            + destination[channel] as f32 * (1. - alpha))
            .round()
            .clamp(0., 255.) as u8;
    }
    destination[3] = (source[3] as f32 + destination[3] as f32 * (1. - alpha))
        .round()
        .clamp(0., 255.) as u8;
}

fn dominant_color(image: &RgbaImage) -> u32 {
    let mut buckets: HashMap<u16, (u64, u64, u64, u32, u32)> = HashMap::new();
    let mut fallback = (0_u64, 0_u64, 0_u64, 0_u32);
    let stride = (image.width().max(image.height()) / 64).max(1);

    for y in (0..image.height()).step_by(stride as usize) {
        for x in (0..image.width()).step_by(stride as usize) {
            let [r, g, b, a] = image.get_pixel(x, y).0;
            if a < 180 {
                continue;
            }
            fallback.0 += u64::from(r);
            fallback.1 += u64::from(g);
            fallback.2 += u64::from(b);
            fallback.3 += 1;
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            let saturation = max - min;
            let luminance = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
            if saturation < 12 || !(20..=238).contains(&luminance) {
                continue;
            }
            let key = (u16::from(r >> 4) << 8) | (u16::from(g >> 4) << 4) | u16::from(b >> 4);
            let bucket = buckets.entry(key).or_default();
            bucket.0 += u64::from(r);
            bucket.1 += u64::from(g);
            bucket.2 += u64::from(b);
            bucket.3 += 1;
            bucket.4 += 1 + u32::from(saturation / 16);
        }
    }

    if let Some((r, g, b, count, _)) = buckets
        .values()
        .max_by_key(|(_, _, _, _, score)| *score)
        .copied()
    {
        if count > 8 {
            let count = u64::from(count);
            return rgb_hex((r / count) as u8, (g / count) as u8, (b / count) as u8);
        }
    }

    if fallback.3 > 0 {
        return rgb_hex(
            (fallback.0 / u64::from(fallback.3)) as u8,
            (fallback.1 / u64::from(fallback.3)) as u8,
            (fallback.2 / u64::from(fallback.3)) as u8,
        );
    }
    0x4A4A52
}

fn rgb_hex(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dominant_color_ignores_transparent_pixels() {
        let mut image = RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 0]));
        for y in 0..8 {
            for x in 0..8 {
                image.put_pixel(x, y, Rgba([210, 44, 70, 255]));
            }
        }
        let color = dominant_color(&image);
        assert_eq!(color, 0xD22C46);
    }

    #[test]
    fn rotated_cover_keeps_transparent_corners() {
        let cover = RgbaImage::from_pixel(ARTWORK_SIZE, ARTWORK_SIZE, Rgba([20, 40, 60, 255]));
        let rotated = rotate_cover(&cover, ROTATION_DEGREES.to_radians());
        assert_eq!(rotated.get_pixel(0, 0).0[3], 0);
        assert_eq!(
            rotated.get_pixel(CANVAS_SIZE / 2, CANVAS_SIZE / 2).0[3],
            255
        );
    }

    #[test]
    fn vinyl_svg_embeds_cover_for_rotation() {
        let cover = RgbaImage::from_pixel(32, 32, Rgba([20, 40, 60, 255]));
        let svg = render_vinyl_svg(&image::DynamicImage::ImageRgba8(cover)).expect("生成黑胶 SVG");
        let svg = String::from_utf8(svg).expect("SVG 必须是 UTF-8");
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains(r#"viewBox="0 0 600 600""#));
        assert!(svg.contains("data:image/png;base64,"));
        assert!(svg.contains(r#"clip-path="url(#labelClip)""#));
        assert!(svg.contains(r#"r="290""#));
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "samewave-cover-cache-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn thumb(size: u32, pixel: [u8; 4]) -> Arc<RenderImage> {
        let image = RgbaImage::from_pixel(size, size, Rgba(pixel));
        Arc::new(RenderImage::new(vec![Frame::new(image)]))
    }

    #[test]
    fn disk_cache_round_trips_thumb() {
        let dir = temp_dir("round-trip");
        let cache = DiskCache::new(dir.clone(), 64);
        assert!(
            cache
                .load("https://example.com/a.jpg", THUMB_SIZE)
                .is_none()
        );
        cache.store(
            "https://example.com/a.jpg",
            &thumb(THUMB_SIZE, [10, 20, 30, 255]),
        );
        let loaded = cache
            .load("https://example.com/a.jpg", THUMB_SIZE)
            .expect("应命中磁盘缓存");
        assert_eq!(
            loaded.as_bytes(0).unwrap(),
            &[10, 20, 30, 255].repeat((THUMB_SIZE * THUMB_SIZE) as usize)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn disk_cache_rejects_wrong_size() {
        let dir = temp_dir("wrong-size");
        let cache = DiskCache::new(dir.clone(), 64);
        cache.store(
            "https://example.com/b.jpg",
            &thumb(THUMB_SIZE, [1, 2, 3, 255]),
        );
        assert!(cache.load("https://example.com/b.jpg", 16).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn disk_cache_prunes_to_budget() {
        let dir = temp_dir("prune");
        let one_mb = (1024 * 1024) as u64;
        let cache = DiskCache::new(dir.clone(), 1);
        // 每张 32px RGBA = 4KB，写入远多于 1MB 的数据。
        for index in 0..(one_mb as usize / 4096 * 2) {
            cache.store(
                &format!("https://example.com/{index}.jpg"),
                &thumb(32, [1, 1, 1, 255]),
            );
        }
        let total: u64 = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.metadata().map(|meta| meta.len()).unwrap_or(0))
            .sum();
        assert!(total <= one_mb, "回收后总大小 {total} 应不超过预算");
        let _ = std::fs::remove_dir_all(dir);
    }
}
