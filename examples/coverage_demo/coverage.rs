pub struct CoverageMap {
    cols: usize,
    rows: usize,
    cells: Vec<bool>,
    cell_w: f32,
    cell_h: f32,
    offset_x: f32,
    offset_y: f32,
}

impl CoverageMap {
    pub fn new(grid_w: f32, grid_h: f32, cell_w: f32, cell_h: f32, ox: f32, oy: f32) -> Self {
        let cols = (grid_w / cell_w).ceil() as usize;
        let rows = (grid_h / cell_h).ceil() as usize;
        Self {
            cols,
            rows,
            cells: vec![false; cols * rows],
            cell_w,
            cell_h,
            offset_x: ox,
            offset_y: oy,
        }
    }

    pub fn mark_radius(&mut self, x: f32, y: f32, radius: f32) {
        let col = ((x - self.offset_x) / self.cell_w) as isize;
        let row = ((y - self.offset_y) / self.cell_h) as isize;
        let r_cols = (radius / self.cell_w).ceil() as isize;
        let r_rows = (radius / self.cell_h).ceil() as isize;
        for dc in -r_cols..=r_cols {
            for dr in -r_rows..=r_rows {
                let c = col + dc;
                let r = row + dr;
                if c >= 0 && c < self.cols as isize && r >= 0 && r < self.rows as isize {
                    self.cells[r as usize * self.cols + c as usize] = true;
                }
            }
        }
    }

    pub fn coverage_pct(&self) -> f32 {
        let covered = self.cells.iter().filter(|&&c| c).count();
        covered as f32 / self.cells.len() as f32 * 100.0
    }

    pub fn covered_cells(&self) -> &[bool] {
        &self.cells
    }

    pub fn dims(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    pub fn cell_size(&self) -> (f32, f32) {
        (self.cell_w, self.cell_h)
    }

    pub fn origin(&self) -> (f32, f32) {
        (self.offset_x, self.offset_y)
    }
}

pub const ZONES: [(f32, f32, f32, f32); 8] = [
    (0.0, 250.0, 0.0, 400.0),
    (250.0, 500.0, 0.0, 400.0),
    (500.0, 750.0, 0.0, 400.0),
    (750.0, 1000.0, 0.0, 400.0),
    (0.0, 250.0, 400.0, 800.0),
    (250.0, 500.0, 400.0, 800.0),
    (500.0, 750.0, 400.0, 800.0),
    (750.0, 1000.0, 400.0, 800.0),
];
