//! Pictures of Drawdoo with made-up data: `look <folder> [scene…]`, as `umodo_try::pictures` describes them.

fn main() {
    umodo_drawdoo::free::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
    umodo_try::pictures(vec![umodo_drawdoo::app]);
}
