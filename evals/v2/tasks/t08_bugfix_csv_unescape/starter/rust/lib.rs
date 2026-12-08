pub fn parse_csv_row(line: &str) -> Vec<String> {
    line.split(',').map(|s| s.to_string()).collect()
}
