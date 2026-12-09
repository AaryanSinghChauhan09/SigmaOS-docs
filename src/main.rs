use sigmaos_docs::*;

fn main() {
    let cfg = Config::default();
    println!("{}", init(cfg.clone()).unwrap_or_default());
    let mut idx = DocIndex::new();
    let mut total = 0;
    for d in &cfg.man_dirs {
        let pages = scan_man_dir(d);
        total += pages.len();
        idx.add_pages(pages);
    }
    println!("man pages indexed: {total}");
    for (sec, n) in idx.section_counts() {
        println!("  man{sec}: {n}");
    }
    for q in std::env::args().skip(1) {
        println!("-- {q}");
        for p in idx.search(&q).iter().take(8) {
            println!(
                "  {}({}).{} — {}",
                p.name,
                p.section,
                if p.compressed { "gz" } else { "" },
                p.description
            );
        }
    }
}
