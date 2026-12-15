pub(super) const COLUMNS: usize = ctdesign::CONTROL_CENTER_COLUMNS as usize;
pub(super) const SPARE_ROWS: usize = 2;

pub(super) type Cell = (usize, usize);

pub(super) fn pack(spans: &[Cell]) -> Vec<Cell> {
    let mut taken: Vec<[bool; COLUMNS]> = Vec::new();
    spans
        .iter()
        .map(|&(columns, rows)| {
            let columns = columns.min(COLUMNS);
            let mut row = 0;
            loop {
                let found = (0..=COLUMNS - columns).find(|&column| {
                    (row..row + rows).all(|r| {
                        taken
                            .get(r)
                            .is_none_or(|line| line[column..column + columns].iter().all(|t| !t))
                    })
                });
                if let Some(column) = found {
                    if taken.len() < row + rows {
                        taken.resize(row + rows, [false; COLUMNS]);
                    }
                    for line in &mut taken[row..row + rows] {
                        line[column..column + columns].fill(true);
                    }
                    return (column, row);
                }
                row += 1;
            }
        })
        .collect()
}

pub(super) fn rows(spans: &[Cell], cells: &[Cell]) -> usize {
    spans
        .iter()
        .zip(cells)
        .map(|((_, rows), (_, row))| row + rows)
        .max()
        .unwrap_or(0)
}

pub(super) fn free(spans: &[Cell], cells: &[Cell], rows: usize) -> Vec<Cell> {
    (0..rows)
        .flat_map(|row| (0..COLUMNS).map(move |column| (column, row)))
        .filter(|&(column, row)| {
            !spans
                .iter()
                .zip(cells)
                .any(|(&(w, h), &(c, r))| (c..c + w).contains(&column) && (r..r + h).contains(&row))
        })
        .collect()
}

pub(super) fn index_for(cells: &[Cell], moving: usize, at: Cell) -> usize {
    cells
        .iter()
        .enumerate()
        .filter(|&(index, &(column, row))| index != moving && (row, column) < (at.1, at.0))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACOS: [Cell; 11] = [
        (2, 1),
        (2, 2),
        (2, 1),
        (2, 1),
        (1, 1),
        (1, 1),
        (1, 1),
        (1, 1),
        (2, 1),
        (4, 1),
        (4, 1),
    ];

    #[test]
    fn macos_27_default_modules_pack_into_its_six_rows() {
        let cells = pack(&MACOS);
        assert_eq!(
            cells,
            [
                (0, 0),
                (2, 0),
                (0, 1),
                (0, 2),
                (2, 2),
                (3, 2),
                (0, 3),
                (1, 3),
                (2, 3),
                (0, 4),
                (0, 5)
            ]
        );
        assert_eq!(rows(&MACOS, &cells), 6);
        assert_eq!(free(&MACOS, &cells, 6 + SPARE_ROWS).len(), 8);
    }

    #[test]
    fn a_small_module_fills_the_first_hole_a_wide_one_left_and_a_drop_lands_before_its_cell() {
        let spans = [(1, 1), (4, 1), (1, 1)];
        assert_eq!(pack(&spans), [(0, 0), (0, 1), (1, 0)]);
        let cells = pack(&MACOS);
        assert_eq!(index_for(&cells, 10, (0, 0)), 0);
        assert_eq!(index_for(&cells, 0, (0, 3)), 5);
        assert_eq!(free(&[(1, 1)], &[(0, 0)], 1), [(1, 0), (2, 0), (3, 0)]);
    }
}
