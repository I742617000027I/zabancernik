pub mod api;
pub mod irc;
pub mod notify;
pub mod store;
mod tls;
pub mod update;

pub use reqwest::Client;

/// Numery stron do pokazania: pierwsza, ostatnia i sąsiedzi bieżącej. `None` = przerwa „…”.
pub fn pager(page: u64, last: u64) -> Vec<Option<u64>> {
    let mut out = Vec::new();
    let mut prev = 0;
    for n in 1..=last {
        if n == 1 || n == last || n.abs_diff(page) <= 1 || (page <= 3 && n <= 4) || (page + 2 >= last && n + 3 >= last) {
            // Pojedynczej brakującej strony nie ma sensu chować.
            match n - prev {
                1 => {}
                2 => out.push(Some(n - 1)),
                _ => out.push(None),
            }
            out.push(Some(n));
            prev = n;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    fn show(page: u64, last: u64) -> String {
        super::pager(page, last).iter().map(|n| n.map_or("…".into(), |n| n.to_string())).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn pager_shows_ends_and_neighbours() {
        assert_eq!(show(1, 1), "1");
        assert_eq!(show(1, 57), "1 2 3 4 … 57");
        assert_eq!(show(5, 57), "1 … 4 5 6 … 57");
        assert_eq!(show(57, 57), "1 … 54 55 56 57");
        assert_eq!(show(2, 4), "1 2 3 4");
    }
}
