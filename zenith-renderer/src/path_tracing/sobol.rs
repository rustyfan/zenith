use super::*;

pub(super) const DIMENSIONS: usize = 2 + 5 * MAX_BOUNCES as usize;

// Joe & Kuo D(6), dimensions 2..=42. Each row holds polynomial bits and initial m_i.
// https://web.maths.unsw.edu.au/~fkuo/sobol/new-joe-kuo-6.21201
// Copyright (c) 2008 Frances Y. Kuo and Stephen Joe. See content/licenses/joe-kuo-sobol.txt.
const PARAMETERS: [(u32, &[u32]); DIMENSIONS - 1] = [
    (0, &[1]),
    (1, &[1, 3]),
    (1, &[1, 3, 1]),
    (2, &[1, 1, 1]),
    (1, &[1, 1, 3, 3]),
    (4, &[1, 3, 5, 13]),
    (2, &[1, 1, 5, 5, 17]),
    (4, &[1, 1, 5, 5, 5]),
    (7, &[1, 1, 7, 11, 19]),
    (11, &[1, 1, 5, 1, 1]),
    (13, &[1, 1, 1, 3, 11]),
    (14, &[1, 3, 5, 5, 31]),
    (1, &[1, 3, 3, 9, 7, 49]),
    (13, &[1, 1, 1, 15, 21, 21]),
    (16, &[1, 3, 1, 13, 27, 49]),
    (19, &[1, 1, 1, 15, 7, 5]),
    (22, &[1, 3, 1, 15, 13, 25]),
    (25, &[1, 1, 5, 5, 19, 61]),
    (1, &[1, 3, 7, 11, 23, 15, 103]),
    (4, &[1, 3, 7, 13, 13, 15, 69]),
    (7, &[1, 1, 3, 13, 7, 35, 63]),
    (8, &[1, 3, 5, 9, 1, 25, 53]),
    (14, &[1, 3, 1, 13, 9, 35, 107]),
    (19, &[1, 3, 1, 5, 27, 61, 31]),
    (21, &[1, 1, 5, 11, 19, 41, 61]),
    (28, &[1, 3, 5, 3, 3, 13, 69]),
    (31, &[1, 1, 7, 13, 1, 19, 1]),
    (32, &[1, 3, 7, 5, 13, 19, 59]),
    (37, &[1, 1, 3, 9, 25, 29, 41]),
    (41, &[1, 3, 5, 13, 23, 1, 55]),
    (42, &[1, 3, 7, 3, 13, 59, 17]),
    (50, &[1, 3, 1, 3, 5, 53, 69]),
    (55, &[1, 1, 5, 5, 23, 33, 13]),
    (56, &[1, 1, 7, 7, 1, 61, 123]),
    (59, &[1, 1, 7, 9, 13, 61, 49]),
    (62, &[1, 3, 3, 5, 3, 55, 33]),
    (14, &[1, 3, 1, 15, 31, 13, 49, 245]),
    (21, &[1, 3, 5, 15, 31, 59, 63, 97]),
    (22, &[1, 3, 1, 11, 11, 11, 77, 249]),
    (38, &[1, 3, 1, 11, 27, 43, 71, 9]),
    (47, &[1, 1, 7, 15, 21, 11, 81, 45]),
];

fn directions() -> [[u32; 32]; DIMENSIONS] {
    let mut table = [[0; 32]; DIMENSIONS];
    for i in 0..32 {
        table[0][i] = 1 << (31 - i);
    }
    for (row, (polynomial, initial)) in table[1..].iter_mut().zip(PARAMETERS) {
        let degree = initial.len();
        for (i, &m) in initial.iter().enumerate() {
            row[i] = m << (31 - i);
        }
        for i in degree..32 {
            let previous = row[i - degree];
            let mut v = previous ^ (previous >> degree);
            for k in 1..degree {
                if polynomial & (1 << (degree - 1 - k)) != 0 {
                    v ^= row[i - k];
                }
            }
            row[i] = v;
        }
    }
    table
}

pub(super) fn upload(gpu: &Arc<Gpu>) -> Result<Arc<Memory>> {
    let table = directions();
    let bytes = bytemuck::cast_slice(&table);
    let buffer = gpu.allocate(bytes.len() as u64, MemoryDomain::Upload)?;
    buffer.write(0, bytes)?;
    buffer.set_debug_name("PathTracing/SobolDirections")?;
    Ok(buffer)
}

#[test]
fn direction_numbers_have_the_expected_binary_precision() {
    let table = directions();
    for row in &table {
        for (bit, &direction) in row.iter().enumerate() {
            assert_eq!(direction.trailing_zeros(), 31 - bit as u32);
        }
    }
    // Unscaled direction numerators, including columns beyond the initial m_i.
    let numerators = |d: usize| std::array::from_fn::<_, 6, _>(|i| table[d][i] >> (31 - i));
    assert_eq!(numerators(0), [1, 1, 1, 1, 1, 1]);
    assert_eq!(numerators(1), [1, 3, 5, 15, 17, 51]);
    assert_eq!(numerators(2), [1, 3, 3, 9, 29, 23]);
}
