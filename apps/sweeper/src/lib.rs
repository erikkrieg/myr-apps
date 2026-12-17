//! Application-owned Minesweeper rules, independent of terminal input and rendering.
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difficulty {
    Beginner,
    Intermediate,
    Expert,
}
impl Difficulty {
    pub const ALL: [Self; 3] = [Self::Beginner, Self::Intermediate, Self::Expert];
    pub fn label(self) -> &'static str {
        match self {
            Self::Beginner => "Beginner",
            Self::Intermediate => "Intermediate",
            Self::Expert => "Expert",
        }
    }
    pub fn dimensions(self) -> (usize, usize, usize) {
        match self {
            Self::Beginner => (9, 9, 10),
            Self::Intermediate => (16, 16, 40),
            Self::Expert => (30, 16, 99),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Playing,
    Won,
    Lost,
}
impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "Ready",
            Self::Playing => "Playing",
            Self::Won => "Cleared!",
            Self::Lost => "Mine hit",
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Cell {
    pub mine: bool,
    pub adjacent: u8,
    pub revealed: bool,
    pub flagged: bool,
}

pub struct Game {
    pub difficulty: Difficulty,
    width: usize,
    height: usize,
    mines: usize,
    cells: Vec<Cell>,
    phase: Phase,
    seed: u64,
    started: Option<Duration>,
    ended: Option<Duration>,
}
impl Game {
    pub fn new(difficulty: Difficulty, seed: u64) -> Self {
        let (width, height, mines) = difficulty.dimensions();
        Self {
            difficulty,
            width,
            height,
            mines,
            cells: vec![Cell::default(); width * height],
            phase: Phase::Ready,
            seed,
            started: None,
            ended: None,
        }
    }
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn mines(&self) -> usize {
        self.mines
    }
    pub fn seed(&self) -> u64 {
        self.seed
    }
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn flags(&self) -> usize {
        self.cells.iter().filter(|c| c.flagged).count()
    }
    pub fn revealed(&self) -> usize {
        self.cells.iter().filter(|c| c.revealed && !c.mine).count()
    }
    pub fn elapsed(&self, now: Duration) -> Duration {
        self.started
            .map(|start| self.ended.unwrap_or(now).saturating_sub(start))
            .unwrap_or_default()
    }
    fn finished(&self) -> bool {
        matches!(self.phase, Phase::Won | Phase::Lost)
    }
    fn neighbors(&self, index: usize) -> Vec<usize> {
        let x = index % self.width;
        let y = index / self.width;
        let mut result = Vec::with_capacity(8);
        for row in y.saturating_sub(1)..=(y + 1).min(self.height - 1) {
            for col in x.saturating_sub(1)..=(x + 1).min(self.width - 1) {
                let other = row * self.width + col;
                if other != index {
                    result.push(other);
                }
            }
        }
        result
    }
    fn plant(&mut self, first: usize) {
        let mut safe = self.neighbors(first);
        safe.push(first);
        let mut candidates: Vec<_> = (0..self.cells.len())
            .filter(|i| !safe.contains(i))
            .collect();
        fastrand::Rng::with_seed(self.seed).shuffle(&mut candidates);
        for &index in candidates.iter().take(self.mines) {
            self.cells[index].mine = true;
        }
        self.count_neighbors();
    }

    /// The actual mine uncovered by a reveal or chord triggers the first wave.
    /// A flag affects input only. It does not shield a mine after the game ends.
    #[cfg(feature = "voxel")]
    pub fn blast_waves(&self) -> Vec<Vec<usize>> {
        let Some(first) = self.cells.iter().position(|c| c.mine && c.revealed) else {
            return Vec::new();
        };
        let mut visited = vec![false; self.cells.len()];
        visited[first] = true;
        let mut waves = vec![vec![first]];
        loop {
            let mut next = Vec::new();
            for &mine in waves.last().unwrap() {
                for i in self.neighbors(mine) {
                    if !visited[i] && self.cells[i].mine {
                        visited[i] = true;
                        next.push(i);
                    }
                }
            }
            if next.is_empty() {
                return waves;
            }
            waves.push(next);
        }
    }
    fn count_neighbors(&mut self) {
        for i in 0..self.cells.len() {
            self.cells[i].adjacent = self
                .neighbors(i)
                .iter()
                .filter(|&&n| self.cells[n].mine)
                .count() as u8;
        }
    }
    pub fn toggle_flag(&mut self, index: usize) {
        if self.finished() {
            return;
        }
        if let Some(cell) = self.cells.get_mut(index).filter(|c| !c.revealed) {
            cell.flagged = !cell.flagged;
        }
    }
    pub fn reveal(&mut self, index: usize, now: Duration) {
        if self.finished()
            || self
                .cells
                .get(index)
                .is_none_or(|c| c.flagged || c.revealed)
        {
            return;
        }
        if self.phase == Phase::Ready {
            self.plant(index);
            self.started = Some(now);
            self.phase = Phase::Playing;
        }
        self.uncover(vec![index], now);
    }
    pub fn chord(&mut self, index: usize, now: Duration) {
        if self.phase != Phase::Playing
            || self
                .cells
                .get(index)
                .is_none_or(|c| !c.revealed || c.adjacent == 0)
        {
            return;
        }
        let neighbors = self.neighbors(index);
        if neighbors.iter().filter(|&&n| self.cells[n].flagged).count()
            == self.cells[index].adjacent as usize
        {
            self.uncover(neighbors, now);
        }
    }
    fn uncover(&mut self, mut pending: Vec<usize>, now: Duration) {
        while let Some(index) = pending.pop() {
            if self.cells[index].revealed || self.cells[index].flagged {
                continue;
            }
            self.cells[index].revealed = true;
            if self.cells[index].mine {
                self.phase = Phase::Lost;
                self.ended = Some(now);
                return;
            }
            if self.cells[index].adjacent == 0 {
                pending.extend(self.neighbors(index));
            }
        }
        if self.revealed() == self.cells.len() - self.mines {
            self.phase = Phase::Won;
            self.ended = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn board(width: usize, height: usize, mines: &[usize]) -> Game {
        let mut game = Game::new(Difficulty::Beginner, 1);
        game.width = width;
        game.height = height;
        game.mines = mines.len();
        game.cells = vec![Cell::default(); width * height];
        for &i in mines {
            game.cells[i].mine = true;
        }
        game.count_neighbors();
        game.phase = Phase::Playing;
        game.started = Some(Duration::from_secs(2));
        game
    }
    #[cfg(feature = "voxel")]
    #[test]
    fn blast_visits_connected_mines_once_even_when_flagged_and_never_wraps() {
        let mut game = board(6, 5, &[0, 5, 7, 8, 13, 14, 21]);
        game.toggle_flag(7);
        assert!(game.blast_waves().is_empty());
        game.reveal(0, Duration::from_secs(9));
        let original = game.cells.clone();
        assert_eq!(
            game.blast_waves(),
            [vec![0], vec![7], vec![8, 13, 14], vec![21]]
        );
        assert_eq!(game.cells, original);
        assert_eq!(
            game.elapsed(Duration::from_secs(20)),
            Duration::from_secs(7)
        );
    }

    #[cfg(feature = "voxel")]
    #[test]
    fn chord_detonates_the_mine_it_actually_uncovered() {
        let mut game = board(4, 4, &[0, 10]);
        game.reveal(1, Duration::ZERO);
        game.toggle_flag(2);
        game.chord(1, Duration::from_secs(1));
        assert_eq!(game.phase(), Phase::Lost);
        assert_eq!(game.blast_waves(), [vec![0]]);
    }

    #[test]
    fn counts_do_not_wrap_across_rows() {
        let game = board(3, 3, &[0, 8]);
        assert_eq!(
            game.cells.iter().map(|c| c.adjacent).collect::<Vec<_>>(),
            vec![0, 1, 0, 1, 2, 1, 0, 1, 0]
        );
    }
    #[test]
    fn first_reveal_is_clear_with_exact_mine_count_for_every_preset() {
        for difficulty in Difficulty::ALL {
            let (width, height, mines) = difficulty.dimensions();
            for first in [0, width - 1, width * height / 2, width * height - 1] {
                for seed in 0..8 {
                    let mut game = Game::new(difficulty, seed);
                    game.reveal(first, Duration::from_secs(5));
                    assert!(!game.cells[first].mine);
                    assert_eq!(game.cells[first].adjacent, 0);
                    assert_eq!(game.cells.iter().filter(|c| c.mine).count(), mines);
                    assert_ne!(game.phase, Phase::Lost);
                }
            }
        }
    }
    #[test]
    fn seed_and_first_cell_reproduce_the_board() {
        let mut a = Game::new(Difficulty::Expert, 42);
        let mut b = Game::new(Difficulty::Expert, 42);
        a.reveal(17, Duration::ZERO);
        b.reveal(17, Duration::ZERO);
        assert_eq!(a.cells, b.cells);
    }
    #[test]
    fn flood_fill_respects_flags_and_win_needs_every_safe_cell() {
        let mut game = board(4, 4, &[0, 1, 4]);
        game.toggle_flag(5);
        game.reveal(15, Duration::from_secs(4));
        assert_eq!(
            game.cells
                .iter()
                .enumerate()
                .filter(|(_, c)| c.revealed)
                .map(|(i, _)| i)
                .collect::<Vec<_>>(),
            vec![2, 3, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
        );
        assert_eq!(game.phase, Phase::Playing);
        game.reveal(5, Duration::from_secs(6));
        assert!(!game.cells[5].revealed);
        game.toggle_flag(5);
        game.reveal(5, Duration::from_secs(8));
        assert_eq!(game.phase, Phase::Won);
        assert_eq!(game.elapsed(Duration::from_secs(90)).as_secs(), 6);
        let final_cells = game.cells.clone();
        game.toggle_flag(0);
        game.reveal(0, Duration::from_secs(100));
        assert_eq!(game.cells, final_cells);
    }
    #[test]
    fn chord_requires_matching_flags_and_incorrect_flags_can_lose() {
        let mut game = board(3, 3, &[0, 8]);
        game.reveal(4, Duration::from_secs(3));
        game.chord(4, Duration::from_secs(4));
        assert_eq!(game.revealed(), 1);
        game.toggle_flag(0);
        game.toggle_flag(8);
        game.chord(4, Duration::from_secs(5));
        assert_eq!(game.phase, Phase::Won);
        let mut wrong = board(3, 3, &[0, 8]);
        wrong.reveal(4, Duration::from_secs(3));
        wrong.toggle_flag(1);
        wrong.toggle_flag(3);
        wrong.chord(4, Duration::from_secs(7));
        assert_eq!(wrong.phase, Phase::Lost);
        assert_eq!(wrong.elapsed(Duration::from_secs(99)).as_secs(), 5);
        let final_cells = wrong.cells.clone();
        wrong.toggle_flag(1);
        wrong.chord(4, Duration::from_secs(100));
        assert_eq!(wrong.cells, final_cells);
    }
    #[test]
    fn flagging_before_first_reveal_does_not_start_the_clock() {
        let mut game = Game::new(Difficulty::Beginner, 1);
        game.toggle_flag(0);
        game.reveal(0, Duration::from_secs(5));
        assert_eq!(game.phase, Phase::Ready);
        assert_eq!(game.elapsed(Duration::from_secs(90)), Duration::ZERO);
        game.reveal(9999, Duration::ZERO);
        game.toggle_flag(9999);
        game.chord(9999, Duration::ZERO);
        assert_eq!(game.flags(), 1);
        game.toggle_flag(0);
        game.reveal(0, Duration::from_secs(100));
        assert_eq!(game.cells[0].adjacent, 0);
    }
}
