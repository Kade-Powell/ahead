use ahead_core::search::{RankedPathMatch, rank_file_paths, recent_path_matches};
use std::{
    hint::black_box,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

fn measure<T: PartialEq + std::fmt::Debug>(
    label: &str,
    samples: usize,
    mut run: impl FnMut() -> T,
) -> T {
    let expected = run();
    let mut times = Vec::with_capacity(samples);
    for _ in 0..samples {
        let start = Instant::now();
        let result = black_box(run());
        times.push(start.elapsed());
        assert_eq!(result, expected);
    }
    times.sort_unstable();
    println!(
        "{label} median={:.3?} p95={:.3?}",
        times[samples / 2],
        times[(samples * 95).div_ceil(100) - 1]
    );
    expected
}

fn main() {
    let samples = if std::env::args().any(|arg| arg == "--smoke") {
        2
    } else {
        31
    };
    let print_matches = std::env::var_os("PRINT_MATCHES").is_some();
    let root = Path::new("/workspace");
    for count in [1_000, 10_000, 100_000] {
        let mut paths: Arc<Vec<PathBuf>> = Arc::new(
            (0..count)
                .map(|index| {
                    let name = match index % 100 {
                        0 => "SessionPanel",
                        1 => "café",
                        _ => "module",
                    };
                    root.join(format!(
                        "src/group_{:04}/{name}_{index:06}.rs",
                        index / 100
                    ))
                })
                .collect(),
        );
        Arc::make_mut(&mut paths).sort_unstable();
        let recent: Vec<_> =
            paths.iter().rev().step_by(count / 20).cloned().collect();
        let active = paths.first().expect("fixture has an active file");
        println!("{count} files, {samples} samples");
        let results = measure("recent", samples, || {
            recent_path_matches(root, black_box(&paths), &recent, Some(active), 40)
        });
        assert_eq!(
            results
                .iter()
                .map(|result| &result.path)
                .collect::<Vec<_>>(),
            std::iter::once(active).chain(&recent).collect::<Vec<_>>()
        );
        for (query, expected) in
            [("xyz", 0), ("SessP", 40.min(count / 100)), ("rs", 40)]
        {
            let results: Vec<RankedPathMatch> = measure(query, samples, || {
                rank_file_paths(
                    root,
                    black_box(&paths).iter(),
                    query,
                    Some(Path::new("src/group_0002")),
                    40,
                    || true,
                )
                .expect("rank files")
            });
            assert_eq!(results.len(), expected);
            for result in results {
                assert_eq!(result.path, root.join(&result.relative_path));
                assert!(!result.positions.is_empty());
                if print_matches {
                    println!("{result:?}");
                }
            }
        }
    }
}
