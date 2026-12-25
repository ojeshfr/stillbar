//! What is playing, from whichever app plays it.
use crate::image::{self, Pixels};
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Instant;
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::*;

type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

#[derive(Clone, Debug)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    pub can_toggle: bool,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    /// How many sessions offer something to play. A browser can have several.
    pub sources: usize,
}
impl Track {
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}
impl PartialEq for Track {
    fn eq(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.sources) == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.sources)
            && (self.can_toggle, self.can_next, self.can_prev, self.can_seek) == (o.can_toggle, o.can_next, o.can_prev, o.can_seek)
            && (self.now() - o.now()).abs() < 1.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Sessions came or went; look again.
    Sessions,
    /// Something about the current one changed.
    Changed,
    /// Title or cover changed.
    Song,
    Toggle,
    Next,
    Prev,
    Seek(f64),
    /// Follow the next session that has something to play.
    Other,
}

const TICKS: f64 = 1e7;

/// A session, as far as choosing between them goes. `id` is the session itself: all tabs of a
/// browser share one `app`, so that alone does not tell them apart.
#[derive(Clone, Debug)]
struct Seen<I> {
    id: I,
    app: String,
    playing: bool,
}

/// A session to be found again in a later list.
#[derive(Clone, Debug)]
struct Mark<I> {
    id: I,
    app: String,
    /// Its place among the sessions of the same app, and how many those were.
    nth: usize,
    of: usize,
}
impl<I: Clone + PartialEq> Mark<I> {
    fn new(all: &[Seen<I>], at: usize) -> Mark<I> {
        let s = &all[at];
        let same = |v: &[Seen<I>]| v.iter().filter(|x| x.app == s.app).count();
        Mark { id: s.id.clone(), app: s.app.clone(), nth: same(&all[..at]), of: same(all) }
    }
    /// Windows does not promise to hand out the same object every time. If it is not there, its place
    /// stands in for it, but only while no session of that app came or went.
    fn find(&self, all: &[Seen<I>]) -> Option<usize> {
        all.iter().position(|s| s.id == self.id).or_else(|| {
            let same: Vec<usize> = (0..all.len()).filter(|&i| all[i].app == self.app).collect();
            same.get(self.nth).copied().filter(|_| same.len() == self.of)
        })
    }
}

/// What plays goes first, then what was followed before, then the order of the list.
fn best<I>(all: &[Seen<I>], held: Option<usize>, app: Option<&str>) -> Option<usize> {
    (0..all.len()).rev().filter(|&i| app.is_none_or(|a| all[i].app == a)).max_by_key(|&i| (all[i].playing, held == Some(i)))
}
/// The choice of the user, else the session Windows calls current, else the best of the rest.
fn choose<I: PartialEq>(all: &[Seen<I>], picked: Option<usize>, current: Option<&Seen<I>>, held: Option<usize>) -> Option<usize> {
    let current = || current.and_then(|c| all.iter().position(|s| s.id == c.id).or_else(|| best(all, held, Some(c.app.as_str()))));
    picked.or_else(current).or_else(|| best(all, held, None))
}
/// The other sessions in the order in which they get their turn.
fn others(n: usize, held: Option<usize>) -> Vec<usize> {
    match held {
        Some(at) => (1..n).map(|k| (at + k) % n).collect(),
        None => (0..n).collect(),
    }
}

/// What the player says it can do.
#[derive(Clone, Copy, Debug, Default)]
struct Can {
    toggle: bool,
    play: bool,
    pause: bool,
    next: bool,
    prev: bool,
    seek: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Deed {
    Toggle,
    Play,
    Pause,
    Next,
    Prev,
    Seek(f64),
}
impl Can {
    fn of(i: &GlobalSystemMediaTransportControlsSessionPlaybackInfo) -> Result<Can> {
        let c = i.Controls()?;
        Ok(Can {
            toggle: c.IsPlayPauseToggleEnabled()?,
            play: c.IsPlayEnabled()?,
            pause: c.IsPauseEnabled()?,
            next: c.IsNextEnabled()?,
            prev: c.IsPreviousEnabled()?,
            seek: c.IsPlaybackPositionEnabled()?,
        })
    }
    /// How to carry out a command; `None` if the player does not take it.
    fn deed(self, c: Cmd, playing: bool) -> Option<Deed> {
        match c {
            Cmd::Toggle if self.toggle => Some(Deed::Toggle),
            Cmd::Toggle if playing => self.pause.then_some(Deed::Pause),
            Cmd::Toggle => self.play.then_some(Deed::Play),
            Cmd::Next => self.next.then_some(Deed::Next),
            Cmd::Prev => self.prev.then_some(Deed::Prev),
            Cmd::Seek(t) => (self.seek && t.is_finite()).then_some(Deed::Seek(t)),
            Cmd::Sessions | Cmd::Changed | Cmd::Song | Cmd::Other => None,
        }
    }
}

/// Where in the player's own time `t` seconds into the song are. `None` if the song has no length.
fn target(t: f64, start: f64, end: f64) -> Option<f64> {
    (end > start).then(|| (start + t).clamp(start, end))
}

/// Title, artist, cover.
type Song = (String, String, Option<Arc<Pixels>>);

/// Keeps the same picture object when nothing changed, so nothing is redrawn. What could not be
/// read is not replaced by what was there before: that belongs to another song.
fn renew(old: Song, new: Option<(String, String, Option<Pixels>)>) -> Song {
    match new {
        Some((t, a, c)) if old.0 == t && old.1 == a && old.2.as_deref() == c.as_ref() => old,
        Some((t, a, c)) => (t, a, c.map(Arc::new)),
        None => Song::default(),
    }
}

fn cover(r: &IRandomAccessStreamReference) -> Option<Pixels> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()?;
    if n == 0 || n > 20_000_000 {
        return None;
    }
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    rd.LoadAsync(n as u32).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b).ok()?;
    image::decode(&b, 400).ok()
}

struct Watch {
    session: Session,
    tokens: [i64; 3],
}
impl Watch {
    fn new(session: Session, tx: &Sender<Cmd>) -> Result<Watch> {
        let send = |c: Cmd| {
            let tx = tx.clone();
            move || {
                let _ = tx.send(c);
                Ok(())
            }
        };
        let (a, b, c) = (send(Cmd::Song), send(Cmd::Changed), send(Cmd::Changed));
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a()))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b()))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c()))?,
        ];
        Ok(Watch { session, tokens })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn plays(i: &GlobalSystemMediaTransportControlsSessionPlaybackInfo) -> Result<bool> {
    Ok(i.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
}
fn seen(s: Session) -> Seen<Session> {
    let app = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
    let playing = s.GetPlaybackInfo().and_then(|i| plays(&i)).unwrap_or(false);
    Seen { id: s, app, playing }
}
fn has_title(s: &Session) -> bool {
    s.TryGetMediaPropertiesAsync().and_then(|a| a.join()).and_then(|p| p.Title()).is_ok_and(|t| !t.is_empty())
}
fn song_of(s: &Session) -> Option<(String, String, Option<Pixels>)> {
    let p = s.TryGetMediaPropertiesAsync().and_then(|a| a.join()).ok()?;
    let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
    let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
    Some((title, artist, p.Thumbnail().ok().and_then(|t| cover(&t))))
}

/// Pass a command on, if the player takes it at this moment.
fn obey(s: &Session, c: Cmd) -> Result<()> {
    let i = s.GetPlaybackInfo()?;
    match Can::of(&i)?.deed(c, plays(&i)?) {
        Some(Deed::Toggle) => s.TryTogglePlayPauseAsync().map(|_| ()),
        Some(Deed::Play) => s.TryPlayAsync().map(|_| ()),
        Some(Deed::Pause) => s.TryPauseAsync().map(|_| ()),
        Some(Deed::Next) => s.TrySkipNextAsync().map(|_| ()),
        Some(Deed::Prev) => s.TrySkipPreviousAsync().map(|_| ()),
        Some(Deed::Seek(t)) => {
            let l = s.GetTimelineProperties()?;
            match target(t, l.StartTime()?.Duration as f64 / TICKS, l.EndTime()?.Duration as f64 / TICKS) {
                Some(t) => s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ()),
                None => Ok(()),
            }
        }
        None => Ok(()),
    }
}

fn read(s: &Session, song: &Song, sources: usize) -> Result<Track> {
    let i = s.GetPlaybackInfo()?;
    let c = Can::of(&i)?;
    let t = s.GetTimelineProperties()?;
    let playing = plays(&i)?;
    let start = t.StartTime()?.Duration as f64 / TICKS;
    let end = t.EndTime()?.Duration as f64 / TICKS - start;
    // The position is as old as its timestamp says.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let age = if playing && stamp > 1e9 { (now - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
    Ok(Track {
        app: s.SourceAppUserModelId()?.to_string(),
        title: song.0.clone(),
        artist: song.1.clone(),
        cover: song.2.clone(),
        playing,
        position: (t.Position()?.Duration as f64 / TICKS - start + age).max(0.0),
        duration: end.max(0.0),
        at: Instant::now(),
        can_toggle: c.deed(Cmd::Toggle, playing).is_some(),
        can_next: c.next,
        can_prev: c.prev,
        can_seek: c.seek && end > 0.0,
        sources,
    })
}

pub fn start(post: Post<Option<Track>>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("media", move || {
        let Ok(m) = Manager::RequestAsync().and_then(|a| a.join()) else { return };
        let send = own.clone();
        let _ = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let send = own.clone();
        let _ = m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let mut watch: Option<Watch> = None;
        // What the user chose, and what is followed now.
        let mut picked: Option<Mark<Session>> = None;
        let mut held: Option<Mark<Session>> = None;
        let mut sources = 0;
        let mut song = Song::default();
        let mut last: Option<Track> = None;
        let mut cmd = Cmd::Sessions;
        loop {
            if matches!(cmd, Cmd::Sessions | Cmd::Other) || watch.is_none() {
                let mut all: Vec<Seen<Session>> = m.GetSessions().map(|v| v.into_iter().map(seen).collect()).unwrap_or_default();
                let current = m.GetCurrentSession().ok().map(seen);
                all.extend(current.clone().filter(|c| !all.iter().any(|s| s.id == c.id || s.app == c.app)));
                let at = held.as_ref().and_then(|h| h.find(&all));
                if cmd == Cmd::Other {
                    // One without a title shows nothing, not even the button that leads away from it.
                    if let Some(i) = others(all.len(), at).into_iter().find(|&i| has_title(&all[i].id)) {
                        picked = Some(Mark::new(&all, i));
                    }
                }
                // Once it is gone, so is the choice.
                let choice = picked.as_ref().and_then(|p| p.find(&all));
                picked = choice.map(|i| Mark::new(&all, i));
                let chosen = choose(&all, choice, current.as_ref(), at);
                held = chosen.map(|i| Mark::new(&all, i));
                sources = all.len();
                let same = matches!((&watch, chosen), (Some(w), Some(i)) if w.session == all[i].id);
                if !same {
                    // Nothing of the old one may show under the new one.
                    song = Song::default();
                    watch = chosen.and_then(|i| Watch::new(all[i].id.clone(), &own).ok());
                    cmd = Cmd::Song;
                }
            }
            if let Some(w) = &watch {
                match cmd {
                    Cmd::Song => song = renew(std::mem::take(&mut song), song_of(&w.session)),
                    Cmd::Toggle | Cmd::Next | Cmd::Prev | Cmd::Seek(_) => {
                        let _ = obey(&w.session, cmd);
                    }
                    Cmd::Sessions | Cmd::Changed | Cmd::Other => {}
                }
            }
            let now = watch.as_ref().and_then(|w| read(&w.session, &song, sources).ok()).filter(|t| !t.title.is_empty());
            if now != last {
                last = now.clone();
                post(now);
            }
            cmd = match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            };
            // Players announce every change several times over.
            while cmd == Cmd::Changed {
                match rx.try_recv() {
                    Ok(c) => cmd = c,
                    Err(_) => break,
                }
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(v: &[(u32, &str, bool)]) -> Vec<Seen<u32>> {
        v.iter().map(|s| Seen { id: s.0, app: s.1.into(), playing: s.2 }).collect()
    }

    #[test]
    fn tabs_of_one_browser_are_told_apart() {
        let all = list(&[(1, "Browser", false), (2, "Browser", true), (3, "Player", false)]);
        for (i, s) in all.iter().enumerate() {
            assert_eq!(Mark::new(&all, i).find(&all), Some(i));
            assert_eq!(choose(&all, None, Some(s), None), Some(i));
        }
        // Another order changes nothing.
        let turned = list(&[(3, "Player", false), (2, "Browser", true), (1, "Browser", false)]);
        assert_eq!(Mark::new(&all, 0).find(&turned), Some(2));
    }
    #[test]
    fn the_button_goes_through_all_of_them() {
        let all = list(&[(1, "Browser", true), (2, "Browser", false), (3, "Browser", false)]);
        let (mut at, mut been) = (Some(0), vec![]);
        for _ in 0..3 {
            at = others(all.len(), at).first().copied();
            // The choice holds, although Windows calls the first one current.
            let picked = Mark::new(&all, at.unwrap()).find(&all);
            assert_eq!(choose(&all, picked, Some(&all[0]), Some(0)), at);
            been.push(at.unwrap());
        }
        assert_eq!(been, [1, 2, 0]);
        assert!(others(1, Some(0)).is_empty() && others(0, None).is_empty());
    }
    #[test]
    fn a_choice_ends_with_its_session() {
        let all = list(&[(1, "Browser", false), (2, "Browser", false), (3, "Player", true)]);
        let mark = Mark::new(&all, 1);
        let left = list(&[(1, "Browser", false), (3, "Player", true)]);
        assert_eq!(mark.find(&left), None);
        assert_eq!(choose(&left, mark.find(&left), None, None), Some(1));
        assert_eq!(choose::<u32>(&[], None, None, None), None);
    }
    #[test]
    fn new_objects_for_the_same_sessions() {
        let all = list(&[(1, "Browser", false), (2, "Browser", false)]);
        let again = list(&[(11, "Browser", false), (12, "Browser", false)]);
        assert_eq!(Mark::new(&all, 1).find(&again), Some(1));
        // Which one is missing cannot be known.
        assert_eq!(Mark::new(&all, 1).find(&again[..1]), None);
    }
    #[test]
    fn without_a_current_one_what_plays_is_followed() {
        let all = list(&[(1, "Player", false), (2, "Browser", true), (3, "Browser", true)]);
        assert_eq!(choose(&all, None, None, None), Some(1));
        assert_eq!(choose(&all, None, None, Some(2)), Some(2));
        assert_eq!(choose(&all, None, None, Some(0)), Some(1));
        let quiet = list(&[(1, "Player", false), (2, "Browser", false)]);
        assert_eq!(choose(&quiet, None, None, Some(1)), Some(1));
        assert_eq!(choose(&quiet, None, None, None), Some(0));
    }
    #[test]
    fn only_what_the_player_offers() {
        let none = Can::default();
        for c in [Cmd::Toggle, Cmd::Next, Cmd::Prev, Cmd::Seek(5.0)] {
            assert_eq!((none.deed(c, true), none.deed(c, false)), (None, None));
        }
        // Playing and pausing without a common switch.
        let two = Can { play: true, pause: true, ..none };
        assert_eq!((two.deed(Cmd::Toggle, true), two.deed(Cmd::Toggle, false)), (Some(Deed::Pause), Some(Deed::Play)));
        assert_eq!(Can { toggle: true, ..two }.deed(Cmd::Toggle, true), Some(Deed::Toggle));
        let seek = Can { seek: true, ..none };
        assert_eq!((seek.deed(Cmd::Seek(5.0), true), seek.deed(Cmd::Seek(f64::NAN), true)), (Some(Deed::Seek(5.0)), None));
    }
    #[test]
    fn seeking_stays_within_the_song() {
        assert_eq!((target(5.0, 10.0, 100.0), target(500.0, 10.0, 100.0), target(-5.0, 10.0, 100.0)), (Some(15.0), Some(100.0), Some(10.0)));
        // A live stream.
        assert_eq!(target(5.0, 0.0, 0.0), None);
    }
    #[test]
    fn nothing_stays_of_the_song_before() {
        let art = || Pixels { w: 1, h: 1, bgra: vec![1, 2, 3, 255] };
        let old = renew(Song::default(), Some(("One".into(), "A".into(), Some(art()))));
        let same = renew(old.clone(), Some(("One".into(), "A".into(), Some(art()))));
        assert!(Arc::ptr_eq(old.2.as_ref().unwrap(), same.2.as_ref().unwrap()));
        let bare = renew(old.clone(), Some(("Two".into(), String::new(), None)));
        assert_eq!((bare.0.as_str(), bare.1.as_str(), bare.2.is_none()), ("Two", "", true));
        let lost = renew(old, None);
        assert!(lost.0.is_empty() && lost.1.is_empty() && lost.2.is_none());
    }
}
