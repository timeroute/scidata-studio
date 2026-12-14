//! Generate a small WRF-like NetCDF sample under tests/data.

use std::path::PathBuf;

#[cfg(feature = "gen-netcdf")]
use std::f64::consts::PI;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tests/data/wrfout_demo.nc"));

    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }

    #[cfg(feature = "gen-netcdf")]
    {
        write_netcdf(&out)?;
        println!("wrote {}", out.display());
        return Ok(());
    }

    #[cfg(not(feature = "gen-netcdf"))]
    {
        let _ = out;
        eprintln!("rebuild with --features gen-netcdf");
        Err("netcdf feature disabled".into())
    }
}

#[cfg(feature = "gen-netcdf")]
fn write_netcdf(path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut file = libnetcdf::create(path)?;
    let n_time = 8usize;
    let n_y = 24usize;
    let n_x = 32usize;

    file.add_dimension("Time", n_time)?;
    file.add_dimension("south_north", n_y)?;
    file.add_dimension("west_east", n_x)?;

    {
        let mut var = file.add_variable::<f32>("T2", &["Time", "south_north", "west_east"])?;
        var.put_attribute("long_name", "Temperature at 2m")?;
        var.put_attribute("units", "K")?;
        let mut values = vec![0f32; n_time * n_y * n_x];
        for t in 0..n_time {
            for j in 0..n_y {
                for i in 0..n_x {
                    let idx = t * n_y * n_x + j * n_x + i;
                    values[idx] = (273.15
                        + 12.0
                        + 3.0 * (2.0 * PI * t as f64 / n_time as f64).sin()
                        + 1.5 * ((i as f64 / n_x as f64) * 2.0 * PI).sin())
                        as f32;
                }
            }
        }
        var.put_values(&values, (0..n_time, 0..n_y, 0..n_x))?;
    }

    {
        let mut var = file.add_variable::<f32>("U10", &["Time", "south_north", "west_east"])?;
        var.put_attribute("long_name", "U at 10m")?;
        var.put_attribute("units", "m s-1")?;
        let values: Vec<f32> = (0..n_time * n_y * n_x)
            .map(|k| ((k % 17) as f32) * 0.2 - 1.5)
            .collect();
        var.put_values(&values, (0..n_time, 0..n_y, 0..n_x))?;
    }

    file.add_attribute("TITLE", "SciData Studio sample WRF-like NetCDF")?;
    Ok(())
}
