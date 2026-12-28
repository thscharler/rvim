use crate::Scenery;
use anyhow::Error;
use dirs::config_dir;
use ini::Ini;
#[cfg(feature = "term")]
use rat_salsa::{
    Control, SalsaAppContext, SalsaContext, TryAsRef,
    event::{QuitEvent, RenderedEvent},
};
#[cfg(feature = "wgpu")]
use rat_salsa_wgpu::{
    Control, SalsaAppContext, SalsaContext, TryAsRef,
    backend::font::installed_mono_fonts,
    event::{QuitEvent, RenderedEvent, WindowEventState, winit_to_crossterm_event},
};
#[cfg(feature = "wgpu")]
use rat_theme4::RatWidgetColor;
use rat_theme4::palette::Palette;
use rat_theme4::theme::SalsaTheme;
use rat_theme4::{create_salsa_theme, salsa_themes};
use rat_widget::event::{ct_event, event_flow};
use rat_widget::text::Locale;
use rat_widget::textarea::TextWrap;
use ratatui::crossterm::event::Event;
#[cfg(feature = "wgpu")]
use ratatui::style::Color;
#[cfg(feature = "wgpu")]
use std::cmp::max;
use std::fs::create_dir_all;
use std::path::PathBuf;
use std::str::FromStr;
use sys_locale::get_locale;
#[cfg(feature = "wgpu")]
use winit::event::WindowEvent;

#[derive(Debug)]
pub struct GlobalState {
    ctx: SalsaAppContext<VIEvent, Error>,
    pub cfg: RVimConfig,
    pub theme: SalsaTheme,
}

impl SalsaContext<VIEvent, Error> for GlobalState {
    fn set_salsa_ctx(&mut self, app_ctx: SalsaAppContext<VIEvent, Error>) {
        self.ctx = app_ctx;
    }

    fn salsa_ctx(&self) -> &SalsaAppContext<VIEvent, Error> {
        &self.ctx
    }
}

impl GlobalState {
    pub fn new(cfg: RVimConfig, theme: SalsaTheme) -> Self {
        Self {
            ctx: Default::default(),
            cfg,
            theme,
        }
    }

    pub fn palette(&self) -> &Palette {
        &self.theme.p
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum VIEvent {
    NoOp,
    Event(Event),
    Rendered,
    Quit,
    StoreConfig,

    SaveFile,
    SetTextWrap(TextWrap),
}

impl From<RenderedEvent> for VIEvent {
    fn from(_: RenderedEvent) -> Self {
        Self::Rendered
    }
}

impl From<QuitEvent> for VIEvent {
    fn from(_: QuitEvent) -> Self {
        Self::Quit
    }
}

#[cfg(feature = "wgpu")]
impl TryFrom<(&WindowEvent, &WindowEventState)> for VIEvent {
    type Error = ();

    fn try_from(value: (&WindowEvent, &WindowEventState)) -> Result<Self, Self::Error> {
        winit_to_crossterm_event(value).map(|v| Self::Event(v))
    }
}

impl TryAsRef<Event> for VIEvent {
    fn try_as_ref(&self) -> Option<&Event> {
        match self {
            VIEvent::Event(e) => Some(e),
            _ => None,
        }
    }
}

impl From<Event> for VIEvent {
    fn from(value: Event) -> Self {
        Self::Event(value)
    }
}

#[derive(Debug)]
pub struct RVimConfig {
    pub loc: Locale,

    pub theme: String,

    pub font: String,
    pub font_size: u32,
    pub window: String,

    pub load_name: String,
    pub load_file: Option<PathBuf>,

    pub wrap: TextWrap,
    pub line_nr: bool,
    pub split: (Vec<u16>, Vec<u16>),
}

impl Default for RVimConfig {
    fn default() -> Self {
        let loc = get_locale().unwrap_or("en-US".into()).replace('-', "_");
        let locale = Locale::from_str(&loc).unwrap_or(Locale::POSIX);

        Self {
            loc: locale,
            theme: "Imperial".to_string(),
            font: Default::default(),
            font_size: 20,
            window: Default::default(),
            load_name: Default::default(),
            load_file: Default::default(),
            line_nr: true,
            wrap: Default::default(),
            split: Default::default(),
        }
    }
}

impl RVimConfig {
    pub fn store(&self, state: &Scenery) -> Result<(), Error> {
        if let Some(config_dir) = config_dir() {
            let config_path = config_dir.join("rvim");
            create_dir_all(&config_path)?;
            let config = config_path.join("rvim.ini");

            let mut ini = if config.exists() {
                Ini::load_from_file(&config)?
            } else {
                Ini::default()
            };

            let mut sec = ini.with_section(Some("ui"));
            sec.set("theme", self.theme.clone());
            sec.set("font", self.font.clone());
            sec.set("font-size", self.font_size.to_string());
            sec.set("linenr", self.line_nr.to_string());

            let mut buf = String::new();
            let mut first = true;
            for l in state.split.area_lengths() {
                if !first {
                    buf.push(',');
                }
                buf.push_str(l.to_string().as_str());
                first = false;
            }
            buf.push(';');
            let mut first = true;
            for l in state.split.hidden_lengths() {
                if !first {
                    buf.push(',');
                }
                buf.push_str(l.to_string().as_str());
                first = false;
            }
            sec.set("split", buf);

            ini.write_to_file(config)?;
        }
        Ok(())
    }

    pub fn load() -> Result<RVimConfig, Error> {
        if let Some(config) = config_dir() {
            let config = config.join("rvim").join("rvim.ini");
            if config.exists() {
                let mut ini = Ini::load_from_file(config)?;
                let sec = ini.with_section(Some("ui"));

                let theme = sec.get("theme").unwrap_or("Imperial").to_string();

                let font = sec.get("font").unwrap_or_default().trim().to_string();
                let font_size = sec
                    .get("font-size")
                    .unwrap_or_default()
                    .parse()
                    .unwrap_or(20u32);
                let window = sec.get("window").unwrap_or_default().to_string();

                let wrap = parse_wrap(sec.get("wrap_text").unwrap_or_default());
                let linenr = sec
                    .get("linenr")
                    .unwrap_or_default()
                    .parse()
                    .unwrap_or(true);

                let mut split_areas = Vec::default();
                let mut split_hidden = Vec::default();
                if let Some(split) = sec.get("split") {
                    let mut s = split.split(';');
                    let areas = s.next().unwrap_or_default();
                    let hidden = s.next().unwrap_or_default();

                    split_areas = areas
                        .split(',')
                        .map(|v| v.parse::<u16>().unwrap_or(1))
                        .collect::<Vec<_>>();
                    split_hidden = hidden
                        .split(',')
                        .map(|v| v.parse::<u16>().unwrap_or(1))
                        .collect::<Vec<_>>();
                }

                Ok(RVimConfig {
                    loc: Default::default(),
                    theme,
                    font,
                    font_size,
                    window,
                    load_name: Default::default(),
                    load_file: None,
                    wrap,
                    line_nr: linenr,
                    split: (split_areas, split_hidden),
                })
            } else {
                Ok(RVimConfig::default())
            }
        } else {
            Ok(RVimConfig::default())
        }
    }
}

fn parse_wrap(txt: &str) -> TextWrap {
    let txt = txt.to_lowercase();
    if txt == "shift" {
        TextWrap::Shift
    } else if txt == "hard" {
        TextWrap::Hard
    } else if txt.starts_with("word(") && txt.ends_with(")") {
        let n = &txt[5..txt.len() - 1];
        let n = n.parse::<u16>().unwrap_or(8);
        TextWrap::Word(n)
    } else {
        TextWrap::default()
    }
}

#[allow(unused)]
pub fn handle_system(event: &Event, ctx: &mut GlobalState) -> Result<Control<VIEvent>, Error> {
    match event {
        ct_event!(resized) => event_flow!({
            #[cfg(feature = "wgpu")]
            {
                ctx.cfg.window = ctx.window_bounds().to_string();
            }
            Control::Changed
        }),
        ct_event!(key press CONTROL-'q') => event_flow!({ Control::Quit }),
        _ => {}
    }

    Ok(Control::Continue)
}

pub fn handle_global(event: &Event, ctx: &mut GlobalState) -> Result<Control<VIEvent>, Error> {
    match event {
        #[cfg(feature = "wgpu")]
        ct_event!(keycode press F(11)) => event_flow!({
            match ctx.window().fullscreen() {
                None => {
                    ctx.window()
                        .set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
                }
                Some(_) => {
                    ctx.window().set_fullscreen(None);
                }
            }
            Control::Changed
        }),
        ct_event!(keycode press F(8)) => event_flow!({
            let themes = salsa_themes();
            let pos = themes
                .iter()
                .position(|v| *v == ctx.theme.name())
                .unwrap_or(0);
            let pos = (pos + 1) % themes.len();
            ctx.theme = create_salsa_theme(&themes[pos]);
            #[cfg(feature = "wgpu")]
            {
                ctx.set_bg_color(ctx.theme.p.color_alias(Color::CONTAINER_BASE_BG));
            }
            ctx.cfg.theme = themes[pos].to_string();
            Control::Changed
        }),
        ct_event!(keycode press SHIFT-F(8)) => event_flow!({
            let themes = salsa_themes();
            let pos = themes
                .iter()
                .position(|v| *v == ctx.theme.name())
                .unwrap_or(0);
            let pos = if pos == 0 {
                themes.len().saturating_sub(1)
            } else {
                pos - 1
            };
            ctx.theme = create_salsa_theme(&themes[pos]);
            #[cfg(feature = "wgpu")]
            {
                ctx.set_bg_color(ctx.theme.p.color_alias(Color::CONTAINER_BASE_BG));
            }
            ctx.cfg.theme = themes[pos].to_string();
            Control::Changed
        }),
        #[cfg(feature = "wgpu")]
        ct_event!(keycode press ALT-F(8)) => event_flow!({
            let font_size = ctx.font_size();
            let new_font_size = font_size + 1;
            ctx.set_font_size(new_font_size);
            ctx.cfg.font_size = new_font_size;
            Control::Changed
        }),
        #[cfg(feature = "wgpu")]
        ct_event!(keycode press ALT_SHIFT-F(8)) => event_flow!({
            let font_size = ctx.font_size();
            let new_font_size = max(8, font_size - 1);
            ctx.set_font_size(new_font_size);
            ctx.cfg.font_size = new_font_size;
            Control::Changed
        }),
        #[cfg(feature = "wgpu")]
        ct_event!(keycode press CONTROL-F(8)) => event_flow!({
            let font = ctx.font_family();
            let installed = installed_mono_fonts();

            let idx = installed.iter().position(|v| v == &font);
            let new_idx = if let Some(idx) = idx {
                if idx + 1 >= installed.len() {
                    0
                } else {
                    idx + 1
                }
            } else {
                0
            };
            _ = ctx.set_font_family(installed[new_idx].as_str());
            ctx.cfg.font = installed[new_idx].clone();
            Control::Changed
        }),
        #[cfg(feature = "wgpu")]
        ct_event!(keycode press CONTROL_SHIFT-F(8)) => event_flow!({
            let font = ctx.font_family();
            let installed = installed_mono_fonts();

            let idx = installed.iter().position(|v| v == &font);
            let new_idx = if let Some(idx) = idx {
                if idx == 0 {
                    installed.len().saturating_sub(1)
                } else {
                    idx - 1
                }
            } else {
                0
            };
            _ = ctx.set_font_family(installed[new_idx].as_str());
            ctx.cfg.font = installed[new_idx].clone();
            Control::Changed
        }),
        _ => {}
    }

    Ok(Control::Continue)
}
