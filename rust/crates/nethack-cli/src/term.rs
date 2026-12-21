//! The terminal: raw mode on an alternate screen, restored on drop.
//! Row 0 is the message line, rows 1..=21 the map, rows 22-23 status.

use std::io::{self, Stdout, Write};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use crossterm::style::{Attribute, Color as TermColor, Print, ResetColor, SetAttribute, SetForegroundColor};
use crossterm::terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, queue};
use nethack_content::Color;
use nethack_engine::PlayerView;

use crate::render::{self, Glyph};

const MAP_TOP: u16 = 1;
const WIDTH: usize = 80;

pub struct Term {
    out: Stdout,
    last: Option<PlayerView>,
}

fn term_color(c: Color) -> TermColor {
    match c {
        Color::Black => TermColor::DarkGrey,
        Color::Red => TermColor::DarkRed,
        Color::Green => TermColor::DarkGreen,
        Color::Brown => TermColor::DarkYellow,
        Color::Blue => TermColor::DarkBlue,
        Color::Magenta => TermColor::DarkMagenta,
        Color::Cyan => TermColor::DarkCyan,
        Color::Gray | Color::NoColor => TermColor::Grey,
        Color::Orange => TermColor::Red,
        Color::BrightGreen => TermColor::Green,
        Color::Yellow => TermColor::Yellow,
        Color::BrightBlue => TermColor::Blue,
        Color::BrightMagenta => TermColor::Magenta,
        Color::BrightCyan => TermColor::Cyan,
        Color::White => TermColor::White,
    }
}

impl Term {
    pub fn new() -> io::Result<Term> {
        terminal::enable_raw_mode()?;
        let mut out = io::stdout();
        queue!(out, EnterAlternateScreen, cursor::Hide, Clear(ClearType::All))?;
        out.flush()?;
        Ok(Term { out, last: None })
    }

    /// Next key press (Windows also reports releases; those are skipped).
    pub fn key(&mut self) -> io::Result<KeyEvent> {
        loop {
            if let Event::Key(k) = event::read()? {
                if k.kind != KeyEventKind::Release {
                    return Ok(k);
                }
            }
        }
    }

    /// Show the cursor on map square `x`, `y` (for picking a position).
    pub fn cursor_at(&mut self, x: u16, y: u16) -> io::Result<()> {
        queue!(self.out, cursor::MoveTo(x, MAP_TOP + y), cursor::Show)?;
        self.out.flush()
    }

    pub fn hide_cursor(&mut self) -> io::Result<()> {
        queue!(self.out, cursor::Hide)?;
        self.out.flush()
    }

    pub fn top_line(&mut self, text: &str) -> io::Result<()> {
        queue!(self.out, cursor::MoveTo(0, 0), Clear(ClearType::CurrentLine), ResetColor, Print(text))?;
        self.out.flush()
    }

    /// Show messages a line at a time, pausing on `--More--` between lines.
    pub fn messages(&mut self, messages: &[String]) -> io::Result<()> {
        self.show_messages(messages, false)
    }

    /// Like [`Term::messages`], and also pause on the last line so a death
    /// message such as `You die...` stays up until the player dismisses it.
    pub fn messages_pause(&mut self, messages: &[String]) -> io::Result<()> {
        self.show_messages(messages, true)
    }

    fn show_messages(&mut self, messages: &[String], pause_last: bool) -> io::Result<()> {
        let pages = render::message_pages(messages, WIDTH);
        for (i, page) in pages.iter().enumerate() {
            let last = i + 1 == pages.len();
            if !last || pause_last {
                self.top_line(&format!("{page} --More--"))?;
                while !matches!(self.key()?.code, KeyCode::Enter | KeyCode::Esc | KeyCode::Char(' ')) {}
            } else {
                self.top_line(page)?;
            }
        }
        if pages.is_empty() {
            self.top_line("")?;
        }
        Ok(())
    }

    pub fn draw(&mut self, view: &PlayerView) -> io::Result<()> {
        for (y, row) in render::map_glyphs(view).iter().enumerate() {
            queue!(self.out, cursor::MoveTo(0, MAP_TOP + y as u16))?;
            for g in row {
                self.glyph(*g)?;
            }
        }
        let [a, b] = render::status_lines(view);
        let base = MAP_TOP + view.height as u16;
        queue!(self.out, ResetColor, SetAttribute(Attribute::Reset))?;
        queue!(self.out, cursor::MoveTo(0, base), Clear(ClearType::CurrentLine), Print(a))?;
        queue!(self.out, cursor::MoveTo(0, base + 1), Clear(ClearType::CurrentLine), Print(b))?;
        self.out.flush()?;
        self.last = Some(view.clone());
        Ok(())
    }

    fn glyph(&mut self, g: Glyph) -> io::Result<()> {
        let color = if g.dim && g.ch != ' ' { TermColor::DarkGrey } else { term_color(g.color) };
        queue!(self.out, SetForegroundColor(color), Print(g.ch))
    }

    pub fn redraw(&mut self) -> io::Result<()> {
        queue!(self.out, Clear(ClearType::All))?;
        if let Some(v) = self.last.take() {
            self.draw(&v)?;
        }
        Ok(())
    }

    /// Draw a text window over the map without waiting.
    pub fn draw_overlay(&mut self, title: &str, lines: &[String]) -> io::Result<()> {
        queue!(self.out, ResetColor, Clear(ClearType::All), cursor::MoveTo(0, 0), Print(title))?;
        for (i, l) in lines.iter().enumerate() {
            queue!(self.out, cursor::MoveTo(1, 2 + i as u16), Print(l))?;
        }
        self.out.flush()
    }

    /// Show a text window until a key is pressed, then restore the map.
    pub fn overlay(&mut self, title: &str, lines: &[String]) -> io::Result<()> {
        self.draw_overlay(title, lines)?;
        let row = 3 + lines.len() as u16;
        queue!(self.out, cursor::MoveTo(1, row), Print("--More--"))?;
        self.out.flush()?;
        self.key()?;
        self.redraw()
    }

    /// Read a line on the message line. `None` if cancelled with Escape.
    pub fn read_line(&mut self, prompt: &str) -> io::Result<Option<String>> {
        let mut text = String::new();
        loop {
            self.top_line(&format!("{prompt}{text}"))?;
            let k = self.key()?;
            match k.code {
                KeyCode::Enter => return Ok(Some(text)),
                KeyCode::Esc => return Ok(None),
                KeyCode::Backspace => {
                    text.pop();
                }
                KeyCode::Char(c) => text.push(c),
                _ => {}
            }
        }
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        let _ = queue!(self.out, ResetColor, cursor::Show, LeaveAlternateScreen);
        let _ = self.out.flush();
        let _ = terminal::disable_raw_mode();
    }
}
