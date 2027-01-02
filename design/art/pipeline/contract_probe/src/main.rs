use oni_models::{catalogue::ContractClass, contract};
fn main() {
    let path = std::env::args().nth(1).expect("GLB path");
    let bytes = std::fs::read(path).expect("read GLB");
    let report = contract::check(&bytes, ContractClass::Mech, 1.5);
    println!("triangles: {}\nsize: {:?}\ncentre: {:?}\nclips: {:?}\nmaterials: {:?}", report.triangles, report.size, report.centre, report.clips, report.materials);
    println!("{}", if report.pass() {"PASS"} else {"FAIL"});
    for (category, reason) in report.failures { println!("{category}: {reason}"); }
}
