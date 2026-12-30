use rnpp_shell::state::{Dispatch, ShellState};
use rnpp_shell::idm;
fn main(){
    let mut h=0; let mut d=0; let mut n=0; let mut u=0;
    for (id,name,_hex) in idm::ALL_IDM {
        let mut s=ShellState::new(); s.new_tab("Normal");
        match s.dispatch(*id) { Dispatch::Handled(_)=>h+=1, Dispatch::NeedsDialog(k)=>{d+=1; println!("DIALOG\t{}\t{}\t{}", id, name, k)}, Dispatch::NotImplemented=>n+=1, Dispatch::Unknown=>u+=1 }
    }
    println!("TOTAL handled={h} dialog={d} notimpl={n} unknown={u} sum={}",h+d+n+u);
}
