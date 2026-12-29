//! Line icons drawn with the painter (no icon font, no image files): the navigation symbols and a few small marks.
//! Every icon is described on a 24 x 24 grid and scaled into the rectangle it is given.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, StrokeKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Home,
    /// A sword: items.
    Items,
    /// A horned face: mobs.
    Mobs,
    /// A scroll: quests.
    Quests,
    /// A shield with a check mark: checks.
    Checks,
    /// A terminal prompt: the advanced command runner.
    Advanced,
    Settings,
    /// Three lines: expand or collapse the menu.
    Menu,
    Search,
    Back,
    /// A cube: 3D model.
    Cube,
    ChevronRight,
    ChevronDown,
    /// An arrow to the right: forward.
    Forward,
    /// A funnel: filters.
    Filter,
    Check,
    Warning,
    Cross,
    /// Stacked machines: the server.
    Server,
    /// Two people: players.
    Players,
    /// An open book: logs.
    Logs,
    /// A parcel with a bow: give an item.
    Gift,
    /// A coin: money.
    Coin,
    /// A padlock: a blocked account.
    Lock,
    /// A bin: delete.
    Trash,
    /// A circular arrow: load again.
    Refresh,
    /// Two overlapping sheets: copy to the clipboard.
    Copy,
}

/// Draws `icon` centred in `rect` with `color`.
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let scale = side / 24.0;
    let origin = rect.center() - egui::vec2(side, side) / 2.0;
    let point = |x: f32, y: f32| Pos2::new(origin.x + x * scale, origin.y + y * scale);
    let stroke = Stroke::new((1.7 * scale).max(1.2), color);
    let line = |points: &[(f32, f32)]| {
        painter.line(points.iter().map(|(x, y)| point(*x, *y)).collect(), stroke);
    };
    let closed = |points: &[(f32, f32)]| {
        let mut path: Vec<Pos2> = points.iter().map(|(x, y)| point(*x, *y)).collect();
        path.push(path[0]);
        painter.line(path, stroke);
    };
    let circle = |x: f32, y: f32, radius: f32| {
        painter.circle_stroke(point(x, y), radius * scale, stroke);
    };
    let rounded = |left: f32, top: f32, right: f32, bottom: f32, radius: f32| {
        painter.rect_stroke(Rect::from_min_max(point(left, top), point(right, bottom)), radius * scale, stroke, StrokeKind::Middle);
    };
    match icon {
        Icon::Home => {
            line(&[(3.5, 11.5), (12.0, 4.0), (20.5, 11.5)]);
            line(&[(6.0, 10.0), (6.0, 20.0), (18.0, 20.0), (18.0, 10.0)]);
            line(&[(10.0, 20.0), (10.0, 14.5), (14.0, 14.5), (14.0, 20.0)]);
        }
        Icon::Items => {
            // Blade from the top right down to the guard, then grip and pommel.
            closed(&[(20.0, 4.0), (20.0, 7.5), (10.5, 17.0), (7.0, 13.5), (16.5, 4.0)]);
            line(&[(5.0, 11.5), (12.5, 19.0)]);
            line(&[(8.0, 16.0), (4.5, 19.5)]);
            circle(4.0, 20.0, 1.2);
        }
        Icon::Mobs => {
            // Head, two horns, eyes and a mouth.
            circle(12.0, 14.0, 7.0);
            line(&[(6.5, 9.5), (4.0, 3.5), (9.0, 7.5)]);
            line(&[(17.5, 9.5), (20.0, 3.5), (15.0, 7.5)]);
            line(&[(8.5, 12.5), (10.5, 13.5)]);
            line(&[(15.5, 12.5), (13.5, 13.5)]);
            line(&[(9.5, 17.5), (12.0, 16.5), (14.5, 17.5)]);
        }
        Icon::Quests => {
            rounded(5.0, 3.5, 19.0, 20.5, 2.5);
            line(&[(8.5, 8.5), (15.5, 8.5)]);
            line(&[(8.5, 12.0), (15.5, 12.0)]);
            line(&[(8.5, 15.5), (12.5, 15.5)]);
        }
        Icon::Checks => {
            closed(&[(12.0, 3.0), (19.5, 6.0), (19.5, 12.0), (12.0, 21.0), (4.5, 12.0), (4.5, 6.0)]);
            line(&[(8.5, 11.5), (11.0, 14.0), (15.5, 9.0)]);
        }
        Icon::Advanced => {
            rounded(3.0, 4.5, 21.0, 19.5, 2.5);
            line(&[(7.0, 9.5), (10.0, 12.0), (7.0, 14.5)]);
            line(&[(12.0, 15.0), (16.5, 15.0)]);
        }
        Icon::Settings => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(4.0, 12.0), (20.0, 12.0)]);
            line(&[(4.0, 17.0), (20.0, 17.0)]);
            for (x, y) in [(9.0, 7.0), (15.0, 12.0), (8.0, 17.0)] {
                painter.circle_filled(point(x, y), 2.2 * scale, color);
            }
        }
        Icon::Menu => {
            for y in [6.5, 12.0, 17.5] {
                line(&[(4.0, y), (20.0, y)]);
            }
        }
        Icon::Search => {
            circle(10.5, 10.5, 6.0);
            line(&[(15.0, 15.0), (20.0, 20.0)]);
        }
        Icon::Back => {
            line(&[(20.0, 12.0), (4.5, 12.0)]);
            line(&[(10.5, 6.0), (4.5, 12.0), (10.5, 18.0)]);
        }
        Icon::Forward => {
            line(&[(4.0, 12.0), (19.5, 12.0)]);
            line(&[(13.5, 6.0), (19.5, 12.0), (13.5, 18.0)]);
        }
        Icon::Cube => {
            closed(&[(12.0, 3.0), (20.0, 7.5), (20.0, 16.5), (12.0, 21.0), (4.0, 16.5), (4.0, 7.5)]);
            line(&[(4.0, 7.5), (12.0, 12.0), (20.0, 7.5)]);
            line(&[(12.0, 12.0), (12.0, 21.0)]);
        }
        Icon::ChevronRight => line(&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)]),
        Icon::ChevronDown => line(&[(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)]),
        Icon::Filter => {
            closed(&[(3.5, 5.0), (20.5, 5.0), (14.0, 12.5), (14.0, 19.5), (10.0, 17.5), (10.0, 12.5)]);
        }
        Icon::Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]),
        Icon::Warning => {
            closed(&[(12.0, 4.0), (21.0, 19.5), (3.0, 19.5)]);
            line(&[(12.0, 10.0), (12.0, 14.5)]);
            painter.circle_filled(point(12.0, 17.0), 1.1 * scale, color);
        }
        Icon::Server => {
            for top in [4.0, 13.5] {
                rounded(3.5, top, 20.5, top + 6.5, 1.0);
                painter.circle_filled(point(7.0, top + 3.25), 1.1 * scale, color);
                line(&[(11.0, top + 3.25), (17.0, top + 3.25)]);
            }
        }
        Icon::Players => {
            circle(9.0, 8.0, 3.8);
            line(&[(2.5, 20.0), (3.5, 15.5), (6.5, 14.0), (11.5, 14.0), (14.5, 15.5), (15.5, 20.0)]);
            line(&[(15.0, 4.8), (17.6, 5.6), (18.6, 8.0), (17.6, 10.4), (15.0, 11.2)]);
            line(&[(17.5, 14.2), (20.3, 15.6), (21.5, 20.0)]);
        }
        Icon::Logs => {
            line(&[(12.0, 6.5), (9.5, 5.0), (3.5, 5.0), (3.5, 18.5), (9.5, 18.5), (12.0, 20.0), (14.5, 18.5), (20.5, 18.5), (20.5, 5.0), (14.5, 5.0), (12.0, 6.5), (12.0, 20.0)]);
            line(&[(6.0, 9.0), (9.5, 9.0)]);
            line(&[(6.0, 12.5), (9.5, 12.5)]);
            line(&[(14.5, 9.0), (18.0, 9.0)]);
            line(&[(14.5, 12.5), (18.0, 12.5)]);
        }
        Icon::Gift => {
            rounded(3.5, 8.5, 20.5, 12.5, 0.5);
            rounded(5.0, 12.5, 19.0, 20.5, 0.5);
            line(&[(12.0, 8.5), (12.0, 20.5)]);
            line(&[(12.0, 8.5), (7.5, 7.5), (7.0, 4.5), (9.5, 4.0), (12.0, 8.5), (14.5, 4.0), (17.0, 4.5), (16.5, 7.5), (12.0, 8.5)]);
        }
        Icon::Coin => {
            circle(12.0, 12.0, 8.5);
            closed(&[(12.0, 7.5), (16.5, 12.0), (12.0, 16.5), (7.5, 12.0)]);
        }
        Icon::Lock => {
            rounded(5.0, 11.0, 19.0, 20.5, 0.5);
            line(&[(8.0, 11.0), (8.0, 7.5), (9.5, 4.5), (12.0, 3.5), (14.5, 4.5), (16.0, 7.5), (16.0, 11.0)]);
            line(&[(12.0, 14.5), (12.0, 17.0)]);
        }
        Icon::Trash => {
            line(&[(4.0, 6.5), (20.0, 6.5)]);
            line(&[(9.0, 6.5), (9.5, 3.5), (14.5, 3.5), (15.0, 6.5)]);
            line(&[(6.0, 6.5), (7.0, 20.5), (17.0, 20.5), (18.0, 6.5)]);
            line(&[(10.0, 10.5), (10.4, 16.5)]);
            line(&[(14.0, 10.5), (13.6, 16.5)]);
        }
        Icon::Refresh => {
            line(&[(19.5, 12.0), (18.5, 16.0), (15.5, 18.8), (12.0, 19.5), (8.2, 18.5), (5.3, 15.5), (4.5, 12.0), (5.3, 8.4), (8.2, 5.5), (12.0, 4.5), (15.6, 5.4), (19.0, 8.5)]);
            line(&[(19.5, 4.0), (19.2, 8.8), (14.6, 8.4)]);
        }
        Icon::Copy => {
            rounded(8.5, 8.5, 20.0, 20.5, 2.5);
            line(&[(15.5, 5.5), (15.5, 4.5), (14.5, 3.5), (5.0, 3.5), (4.0, 4.5), (4.0, 15.0), (5.0, 16.0), (6.0, 16.0)]);
        }
        Icon::Cross => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
    }
}
