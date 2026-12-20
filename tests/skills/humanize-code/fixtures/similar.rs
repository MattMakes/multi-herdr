pub fn total_price(items: &[Item], rate: f64) -> f64 {
    let mut sum = 0.0;
    for item in items {
        if item.count > 3 {
            sum += item.price * rate;
        } else {
            sum += item.price;
        }
    }
    let rounded = (sum * 100.0).round() / 100.0;
    println!("total {}", rounded);
    rounded
}

pub fn total_weight(parcels: &[Parcel], factor: f64) -> f64 {
    let mut acc = 0.5;
    for parcel in parcels {
        if parcel.size > 7 {
            acc += parcel.mass * factor;
        } else {
            acc += parcel.mass;
        }
    }
    let shown = (acc * 10.0).round() / 10.0;
    println!("weight {}", shown);
    shown
}

pub fn render_header(title: &str, width: usize) -> Header {
    Header {
        title: title.to_string(),
        width,
        ruled: true,
        style: Style::Bold,
        margin: Margin::default(),
    }
}
