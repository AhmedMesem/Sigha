











use crate::{convert, Args};


#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    
    Convert { input: String, target: String },
}


#[derive(Debug, PartialEq, Eq)]
pub struct Usage(pub String);






pub fn plan(args: &[String]) -> Result<Plan, Usage> {
    match args {
        [input, target] => {
            if input.is_empty() || target.is_empty() {
                return Err(Usage("an empty path is not a file".into()));
            }
            Ok(Plan::Convert { input: input.clone(), target: target.clone() })
        }
        [] => Err(Usage("no paths: one input and one output".into())),
        [one] => Err(Usage(format!("only {one} was given: a conversion takes an input and an output"))),
        _ => Err(Usage(format!("{} paths were given: a conversion takes one input and one output", args.len()))),
    }
}






pub fn convert_paths(args: &[String]) -> i32 {
    let plan = match plan(args) {
        Ok(p) => p,
        Err(Usage(why)) => {
            eprintln!("sigha: {why}");
            eprintln!("usage: sigha <input> <output>    the output's extension names the target format");
            return 2;
        }
    };
    match plan {
        Plan::Convert { input, target } => {
            let a = Args { input, target, ..Default::default() };
            match convert(&a) {
                Ok(line) => {
                    println!("{line}");
                    0
                }
                Err(why) => {
                    eprintln!("sigha: {why}");
                    1
                }
            }
        }
    }
}
