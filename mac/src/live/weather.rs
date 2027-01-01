//! Weather from Open-Meteo, free, no key. Port of notch/weather.py.
use super::{Hub, http};
use serde_json::Value;

const EVERY: u64 = 15 * 60;

#[derive(Clone, Debug, PartialEq)]
pub struct City {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub name: String,
    pub temp: String,
    pub desc: &'static str,
    pub icon: &'static str, // clear, partly, cloud, fog, rain, snow, storm
    pub day: bool,
}

/// The cities in config.json, else Toronto and New York.
pub fn cities(v: Option<&Value>) -> Vec<City> {
    let one = |c: &Value| Some(City { name: c[0].as_str()?.into(), lat: c[1].as_f64()?, lon: c[2].as_f64()? });
    let own: Vec<City> = v.and_then(Value::as_array).into_iter().flatten().filter_map(one).collect();
    if !own.is_empty() {
        return own;
    }
    [("Toronto", 43.6532, -79.3832), ("New York", 40.7128, -74.0060)]
        .map(|(n, lat, lon)| City { name: n.into(), lat, lon })
        .into()
}

/// Weather code to words and icon.
fn code(n: i64) -> (&'static str, &'static str) {
    match n {
        0 => ("Clear", "clear"),
        1 => ("Mostly clear", "clear"),
        2 => ("Partly cloudy", "partly"),
        3 => ("Cloudy", "cloud"),
        45 | 48 => ("Fog", "fog"),
        51 | 53 | 55 => ("Drizzle", "rain"),
        56 | 57 => ("Freezing drizzle", "rain"),
        61 => ("Light rain", "rain"),
        63 => ("Rain", "rain"),
        65 => ("Heavy rain", "rain"),
        66 | 67 => ("Freezing rain", "rain"),
        71 => ("Light snow", "snow"),
        73 => ("Snow", "snow"),
        75 => ("Heavy snow", "snow"),
        77 => ("Snow grains", "snow"),
        80 | 81 => ("Showers", "rain"),
        82 => ("Heavy showers", "rain"),
        85 | 86 => ("Snow showers", "snow"),
        95 | 96 | 99 => ("Thunderstorm", "storm"),
        _ => ("", "cloud"),
    }
}

/// None when a city is missing or the answer has another shape.
pub fn parse(cities: &[City], body: &[u8]) -> Option<Vec<Now>> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let all = v.as_array().map_or(std::slice::from_ref(&v), Vec::as_slice);
    if all.len() < cities.len() {
        return None;
    }
    let one = |(c, d): (&City, &Value)| {
        let now = &d["current"];
        let (desc, icon) = code(now["weather_code"].as_f64()? as i64);
        let temp = format!("{}°", now["temperature_2m"].as_f64()?.round_ties_even() as i64);
        Some(Now { name: c.name.clone(), temp, desc, icon, day: now["is_day"].as_i64() != Some(0) })
    };
    cities.iter().zip(all).map(one).collect()
}

fn fetch(cities: &[City]) -> Option<Vec<Now>> {
    let list = |f: fn(&City) -> f64| cities.iter().map(|c| f(c).to_string()).collect::<Vec<_>>().join(",");
    let path = format!(
        "/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day&timezone=auto",
        list(|c| c.lat),
        list(|c| c.lon)
    );
    let r = http::get("api.open-meteo.com", &path, "").ok()?;
    if r.status == 200 { parse(cities, &r.body) } else { None }
}

/// The place he means, with Open-Meteo's free search. Ok(None) when there is no such city.
pub fn find(name: &str) -> crate::sys::Result<Option<City>> {
    let path = format!("/v1/search?count=1&language=en&name={}", crate::shell::quote(name));
    let r = http::get("geocoding-api.open-meteo.com", &path, "")?;
    let v: Value = serde_json::from_slice(&r.body).unwrap_or_default();
    let (c, near) = (&v["results"][0], |v: &Value| Some((v.as_f64()? * 1e4).round() / 1e4));
    let one = || Some(City { name: c["name"].as_str()?.into(), lat: near(&c["latitude"])?, lon: near(&c["longitude"])? });
    Ok(one())
}

pub fn run(hub: &Hub) {
    loop {
        let cities = hub.cities();
        // no cities means the settings are not read yet
        let got = if cities.is_empty() { None } else { fetch(&cities) };
        let wait = if got.is_some() { EVERY } else { 60 };
        if let Some(w) = got {
            hub.live(|l| l.weather = w);
        }
        hub.wait_cities(&cities, wait);
    }
}
