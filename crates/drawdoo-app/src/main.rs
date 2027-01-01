fn main() {
    #[cfg(windows)]
    if drawdoo_free::early() {
        return;
    }
    umodo_sdk::serve(umodo_drawdoo::app);
}
