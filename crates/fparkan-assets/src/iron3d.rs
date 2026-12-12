/// iron3d.dll RVA 0x35d50. ECX points four bytes into the widget.
/// The two coordinates are passed by address and only AL is returned.
pub(crate) fn rect_contains(rect: &[i32; 7], x: &i32, y: &i32) -> bool {
    if *x < rect[2] {
        return false;
    }
    if *x >= rect[5] {
        return false;
    }
    if *y < rect[3] {
        return false;
    }
    if *y >= rect[6] {
        return false;
    }
    true
}
