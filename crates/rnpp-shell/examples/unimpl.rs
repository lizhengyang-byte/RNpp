use rnpp_shell::{
    idm,
    state::{Dispatch, ShellState},
};
fn main() {
    let mut n = 0;
    for (id, m, en) in idm::ALL_IDM {
        let mut s = ShellState::new();
        s.new_tab("Normal");
        if matches!(s.dispatch(*id), Dispatch::NotImplemented) {
            println!("{m}\t{en}");
            n += 1;
        }
    }
    eprintln!("unimplemented: {n}");
}
