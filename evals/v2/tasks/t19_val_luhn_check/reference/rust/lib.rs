pub fn is_valid_luhn(raw: &str) -> bool {
    let mut digits = Vec::new();
    for ch in raw.chars() {
        if ch == ' ' || ch == '-' {
            continue;
        }
        if let Some(d) = ch.to_digit(10) {
            digits.push(d as i64);
        } else {
            return false;
        }
    }
    if digits.len() < 2 {
        return false;
    }
    let mut sum = 0;
    let mut dbl = false;
    for &d in digits.iter().rev() {
        let mut v = if dbl { d * 2 } else { d };
        if v > 9 {
            v -= 9;
        }
        sum += v;
        dbl = !dbl;
    }
    sum % 10 == 0
}
