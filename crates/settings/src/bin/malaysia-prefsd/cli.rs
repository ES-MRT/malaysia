use std::process::ExitCode;

use zbus::blocking::Connection;
use zbus::message::Message;
use zbus::zvariant::DynamicType;

use ctappearance::preferences::{BUS_NAME as NAME, OBJECT_PATH as PATH};

const USAGE: &str = "usage: malaysia-prefsd read [domain [key]] | write domain key value | delete domain key | domains";

pub fn run(arguments: &[String]) -> ExitCode {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = Connection::session().and_then(|connection| {
        let domains = || -> zbus::Result<Vec<String>> {
            call(&connection, "Domains", &())?.body().deserialize()
        };
        let read = |domain: &str| -> zbus::Result<String> {
            call(&connection, "Read", &(domain,))?.body().deserialize()
        };
        match words.as_slice() {
            ["domains"] => println!("{}", domains()?.join(", ")),
            ["read"] => {
                for domain in domains()? {
                    println!("# {domain}\n{}", read(&domain)?);
                }
            }
            ["read", domain] => print!("{}", read(domain)?),
            ["read", domain, key] => match value_at(&read(domain)?, key) {
                Some(value) => println!("{value}"),
                None => {
                    eprintln!("{domain} has no {key}");
                    return Ok(ExitCode::FAILURE);
                }
            },
            ["write", domain, key, value] => {
                call(&connection, "Write", &(domain, key, value))?;
            }
            ["delete", domain, key] => {
                call(&connection, "Delete", &(domain, key))?;
            }
            _ => {
                eprintln!("{USAGE}");
                return Ok(ExitCode::FAILURE);
            }
        }
        Ok(ExitCode::SUCCESS)
    });
    result.unwrap_or_else(|error| {
        eprintln!("malaysia-prefsd: {error}");
        ExitCode::FAILURE
    })
}

fn call<B>(connection: &Connection, method: &str, body: &B) -> zbus::Result<Message>
where
    B: serde::Serialize + DynamicType,
{
    connection.call_method(Some(NAME), PATH, Some(NAME), method, body)
}

fn value_at(text: &str, key: &str) -> Option<toml::Value> {
    let mut value = toml::Value::Table(text.parse().ok()?);
    for name in key.split('.') {
        value = value.as_table_mut()?.remove(name)?;
    }
    Some(value)
}
