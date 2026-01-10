use serde::Deserialize;

#[derive(Deserialize, Debug)]
pub struct BrewPackageVersion {
    pub stable: String,
}

#[derive(Deserialize, Debug)]
pub struct BrewFormula {
    pub name: String,
    pub full_name: String,
    pub tap: String,
    pub dependencies: Vec<String>,
    pub versions: BrewPackageVersion,
}

#[derive(Deserialize, Debug)]
pub struct BrewCask {
    pub token: String,
    pub full_token: String,
    pub tap: String,
}

#[derive(Deserialize, Debug)]
pub struct BrewInfo {
    pub formulae: Vec<BrewFormula>,
    pub casks: Vec<BrewCask>,
}
