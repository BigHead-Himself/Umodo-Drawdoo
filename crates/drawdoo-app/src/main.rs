fn main() {
    #[cfg(windows)]
    if drawdoo_free::early() {
        return;
    }
    umodo_sdk::run::serve(umodo_drawdoo::app);
}
