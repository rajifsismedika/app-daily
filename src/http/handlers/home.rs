use laravel::head::{self, Head};
use laravel::inertia::{self, Page};

pub async fn show() -> Page {
    head::merge(Head::new().title("Beranda"));

    inertia::render("Home", ())
}
