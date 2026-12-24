#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuFocus {
    #[default]
    Content,
    Previous,
    Next,
    Footer(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Hub,
    Lessons,
    Routes,
    Preview,
    Settings,
    Session,
    More,
}

pub const LESSON_ORDER: [usize; 8] = [7, 0, 1, 2, 3, 4, 5, 6];

impl Panel {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Hub => "training.hub",
            Self::Lessons => "training.learn",
            Self::Routes => "training.catalog",
            Self::Preview => "training.route_preview",
            Self::Settings => "training.dummy_pace",
            Self::Session => "training.session",
            Self::More => "training.more",
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn name(self) -> &'static str {
        match self {
            Self::Hub => "hub",
            Self::Lessons => "lessons",
            Self::Routes => "routes",
            Self::Preview => "preview",
            Self::Settings => "settings",
            Self::Session => "session",
            Self::More => "more",
        }
    }

    pub fn pages(self) -> usize {
        match self {
            Self::Lessons => 2,
            Self::Routes => 4,
            _ => 1,
        }
    }

    pub fn count(self, page: usize) -> usize {
        match self {
            Self::Hub | Self::Lessons | Self::Settings | Self::Session => 4,
            Self::Routes => (17 - page * 5).min(5),
            Self::Preview => 2,
            Self::More => 6,
        }
    }

    pub fn columns(self) -> usize {
        match self {
            Self::Hub | Self::Lessons | Self::Preview => 2,
            _ => 1,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Menu {
    focus: [MenuFocus; 7],
    cursor: [usize; 7],
    page: [usize; 7],
    pub preview_route: usize,
}

impl Menu {
    pub fn focus(&self, panel: Panel) -> MenuFocus {
        self.focus[panel.index()]
    }

    pub fn cursor(&self, panel: Panel) -> usize {
        self.cursor[panel.index()]
    }

    pub fn page(&self, panel: Panel) -> usize {
        self.page[panel.index()]
    }

    pub fn select(&mut self, panel: Panel, cursor: usize) {
        self.cursor[panel.index()] = cursor;
        self.focus[panel.index()] = MenuFocus::Content;
    }

    pub fn footer(&mut self, panel: Panel, item: usize) {
        self.focus[panel.index()] = MenuFocus::Footer(item);
    }

    pub fn turn_page(&mut self, panel: Panel, direction: i32) {
        let index = panel.index();
        self.page[index] =
            (self.page[index] as i32 + direction).clamp(0, panel.pages() as i32 - 1) as usize;
        self.cursor[index] = self.cursor[index].min(panel.count(self.page[index]) - 1);
        self.focus[index] = if direction > 0 {
            if self.page[index] + 1 < panel.pages() {
                MenuFocus::Next
            } else {
                MenuFocus::Previous
            }
        } else if self.page[index] > 0 {
            MenuFocus::Previous
        } else {
            MenuFocus::Next
        };
    }

    pub fn navigate(&mut self, panel: Panel, vertical: i32, horizontal: i32) {
        let index = panel.index();
        let cursor = self.cursor[index];
        let count = panel.count(self.page[index]);
        let columns = panel.columns();
        let pager = panel.pages() > 1;
        let first_pager = if self.page[index] > 0 {
            MenuFocus::Previous
        } else {
            MenuFocus::Next
        };
        self.focus[index] = match self.focus[index] {
            MenuFocus::Content => {
                if vertical > 0 && cursor / columns == (count - 1) / columns {
                    if pager {
                        first_pager
                    } else {
                        MenuFocus::Footer(0)
                    }
                } else {
                    let row = (cursor as i32 / columns as i32 + vertical)
                        .clamp(0, (count - 1) as i32 / columns as i32)
                        as usize;
                    let column = (cursor as i32 % columns as i32 + horizontal)
                        .clamp(0, columns as i32 - 1) as usize;
                    self.cursor[index] = (row * columns + column).min(count - 1);
                    MenuFocus::Content
                }
            }
            MenuFocus::Previous | MenuFocus::Next => {
                if vertical < 0 {
                    self.cursor[index] = count - 1;
                    MenuFocus::Content
                } else if vertical > 0 {
                    MenuFocus::Footer(0)
                } else if horizontal < 0 && self.page[index] > 0 {
                    MenuFocus::Previous
                } else if horizontal > 0 && self.page[index] + 1 < panel.pages() {
                    MenuFocus::Next
                } else {
                    self.focus[index]
                }
            }
            MenuFocus::Footer(item) => {
                if vertical < 0 {
                    if pager {
                        first_pager
                    } else {
                        MenuFocus::Content
                    }
                } else {
                    MenuFocus::Footer((item as i32 + horizontal).clamp(0, 2) as usize)
                }
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hub_and_value_page_have_visible_footer_without_top_region() {
        let mut menu = Menu::default();
        menu.navigate(Panel::Hub, -1, 0);
        assert_eq!(menu.focus(Panel::Hub), MenuFocus::Content);
        assert_eq!(menu.cursor(Panel::Hub), 0);
        menu.navigate(Panel::Hub, 1, 0);
        assert_eq!(menu.cursor(Panel::Hub), 2);
        menu.navigate(Panel::Hub, 1, 0);
        assert_eq!(menu.focus(Panel::Hub), MenuFocus::Footer(0));
        menu.navigate(Panel::Hub, 0, 1);
        menu.navigate(Panel::Hub, 0, 1);
        menu.navigate(Panel::Hub, -1, 0);
        assert_eq!(menu.cursor(Panel::Hub), 2);
        for _ in 0..4 {
            menu.navigate(Panel::Settings, 1, 0);
        }
        assert_eq!(menu.focus(Panel::Settings), MenuFocus::Footer(0));
        menu.navigate(Panel::Settings, -1, 0);
        assert_eq!(menu.cursor(Panel::Settings), 3);
    }

    #[test]
    fn all_lessons_and_routes_have_real_paged_targets() {
        let mut menu = Menu::default();
        let mut lessons = Vec::new();
        let mut routes = Vec::new();
        for (panel, coverage) in [(Panel::Lessons, &mut lessons), (Panel::Routes, &mut routes)] {
            for page in 0..panel.pages() {
                assert_eq!(menu.page(panel), page);
                for index in 0..panel.count(page) {
                    menu.select(panel, index);
                    coverage.push(if panel == Panel::Lessons {
                        LESSON_ORDER[page * 4 + index]
                    } else {
                        crate::training::REFERENCE_ORDER[page * 5 + index]
                    });
                }
                menu.navigate(panel, 1, 0);
                assert!(matches!(
                    menu.focus(panel),
                    MenuFocus::Previous | MenuFocus::Next
                ));
                if page + 1 < panel.pages() {
                    menu.turn_page(panel, 1);
                }
            }
            menu.turn_page(panel, 1);
            assert_eq!(menu.page(panel), panel.pages() - 1);
            assert!(menu.cursor(panel) < panel.count(menu.page(panel)));
            assert_eq!(menu.focus(panel), MenuFocus::Previous);
        }
        assert_eq!(lessons, LESSON_ORDER);
        assert_eq!(routes, crate::training::REFERENCE_ORDER);
    }

    #[test]
    fn page_and_focus_memory_are_independent_of_committed_practice() {
        let mut training = crate::training::Training::default();
        training.menu.select(Panel::Hub, 1);
        training.menu.turn_page(Panel::Routes, 1);
        training.menu.select(Panel::Routes, 3);
        training.menu.preview_route = 14;
        training.menu.select(Panel::Preview, 1);
        assert_eq!(training.selected_route, 5);
        assert_eq!(training.pace, crate::training::PracticePace::StepByStep);
        training.reset();
        assert_eq!(training.menu.cursor(Panel::Hub), 1);
        assert_eq!(training.menu.page(Panel::Routes), 1);
        assert_eq!(training.menu.cursor(Panel::Routes), 3);
        assert_eq!(training.menu.cursor(Panel::Preview), 1);
    }
}
