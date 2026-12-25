pub(super) const COLUMNS: usize = malaysia_design::CONTROL_CENTER_COLUMNS as usize;
pub(super) const SPARE_ROWS: usize = 2;
pub(super) const FARTHEST_ROW: usize = 255;

pub(super) type Cell = (usize, usize);

pub(super) fn pack(spans: &[Cell], wanted: &[Option<Cell>]) -> Vec<Cell> {
    let mut taken: Vec<[bool; COLUMNS]> = Vec::new();
    spans
        .iter()
        .enumerate()
        .map(|(index, &(columns, rows))| {
            let columns = columns.min(COLUMNS);
            let (start_column, start_row) = wanted
                .get(index)
                .copied()
                .flatten()
                .filter(|&(_, row)| row <= FARTHEST_ROW)
                .unwrap_or((0, 0));
            let fits = |taken: &Vec<[bool; COLUMNS]>, column: usize, row: usize| {
                (row..row + rows).all(|r| {
                    taken
                        .get(r)
                        .is_none_or(|line| line[column..column + columns].iter().all(|t| !t))
                })
            };
            let mut row = start_row;
            loop {
                let first = match row == start_row {
                    true => start_column.min(COLUMNS - columns),
                    false => 0,
                };
                if let Some(column) = (first..=COLUMNS - columns).find(|&c| fits(&taken, c, row)) {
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
        let cells = pack(&MACOS, &[]);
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
    fn a_small_module_fills_the_first_hole_a_wide_one_left_and_a_free_cell_list_skips_taken_ones() {
        let spans = [(1, 1), (4, 1), (1, 1)];
        assert_eq!(pack(&spans, &[]), [(0, 0), (0, 1), (1, 0)]);
        assert_eq!(free(&[(1, 1)], &[(0, 0)], 1), [(1, 0), (2, 0), (3, 0)]);
    }

    #[test]
    fn a_module_takes_its_wanted_cell_and_one_it_displaces_moves_to_the_next_free_cell_after_its_own()
     {
        let spans = [(1, 1), (1, 1), (1, 1), (2, 1)];
        let wanted = [Some((1, 0)), Some((0, 0)), Some((1, 0)), Some((3, 2))];
        assert_eq!(pack(&spans, &wanted), [(1, 0), (0, 0), (2, 0), (2, 2)]);
    }

    #[test]
    fn a_wanted_cell_past_the_farthest_row_is_packed_like_no_cell() {
        assert_eq!(pack(&[(1, 1)], &[Some((2, FARTHEST_ROW))]), [(2, 255)]);
        assert_eq!(pack(&[(1, 1)], &[Some((2, usize::MAX))]), [(0, 0)]);
    }
}
