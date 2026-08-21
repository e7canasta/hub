use std::{collections::BTreeMap, env, path::PathBuf, process::Command};

use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Debug, Deserialize)]
struct Package {
    name: String,
    dependencies: Vec<Dependency>,
}

#[derive(Debug, Deserialize)]
struct Dependency {
    name: String,
}

fn workspace_manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("Cargo.toml")
}

/// Que no puede declarar un `ctx-*` en su `Cargo.toml`: ni los bounded
/// contexts ni `mana-motores` pueden depender de datos persistentes.
///
/// Otro `ctx-*`, porque los contextos se cruzan solo en `mana-app`. Y
/// `mana-observation`, que no es un contexto de negocio pero posee tablas: si un
/// contexto pudiera importarlo, seria la puerta trasera por la que dos
/// contextos vuelven a tocarse a traves de la proyeccion.
fn dependencia_de_datos_prohibida(dependencia: &str) -> bool {
    dependencia.starts_with("ctx-") || dependencia == "mana-observation"
}

fn violations(metadata: &Metadata) -> Vec<String> {
    metadata
        .packages
        .iter()
        .filter(|package| package.name.starts_with("ctx-") || package.name == "mana-motores")
        .flat_map(|package| {
            package
                .dependencies
                .iter()
                .filter(|dependency| dependencia_de_datos_prohibida(&dependency.name))
                .map(|dependency| format!("{} -> {}", package.name, dependency.name))
        })
        .collect()
}

fn verify_contexts() -> Result<(), String> {
    let manifest = workspace_manifest();
    let output = Command::new("cargo")
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--manifest-path",
            manifest
                .to_str()
                .ok_or_else(|| "manifest path invalido".to_owned())?,
        ])
        .output()
        .map_err(|error| format!("no se pudo ejecutar cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata: Metadata = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("metadata invalido: {error}"))?;
    let errors = violations(&metadata);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "dependencias entre bounded contexts prohibidas: {}",
            errors.join(", ")
        ))
    }
}

/// Que un handler lea el segmento equivocado del path no rompe la compilacion:
/// devuelve `404` con un identificador que es en realidad un literal de la
/// ruta. Paso durante F1-F8 con las cinco rutas de alerta, y sobrevivio porque
/// nada lo verificaba.
///
/// La regla: para cada handler registrado, todo `path_segment(&request, N)`
/// tiene que apuntar a un `:parametro` del patron declarado en `rutas.toml`.
fn verify_route_segments() -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let rutas = std::fs::read_to_string(root.join("rutas.toml"))
        .map_err(|error| format!("no se pudo leer rutas.toml: {error}"))?;
    let patterns = route_patterns(&rutas);

    let mut errors = Vec::new();
    let dir = root.join("crates/mana-http/src");
    let entries =
        std::fs::read_dir(&dir).map_err(|error| format!("no se pudo leer {dir:?}: {error}"))?;
    for entry in entries {
        let path = entry
            .map_err(|error| format!("entrada invalida: {error}"))?
            .path();
        if path.extension().and_then(|value| value.to_str()) != Some("rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path)
            .map_err(|error| format!("no se pudo leer {path:?}: {error}"))?;
        errors.extend(segment_violations(&source, &patterns));
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "handlers que leen el segmento equivocado: {}",
            errors.join(", ")
        ))
    }
}

/// `id -> patron` desde `rutas.toml`, sin traer un parser TOML a xtask.
fn route_patterns(source: &str) -> BTreeMap<String, String> {
    let mut patterns = BTreeMap::new();
    let mut id: Option<String> = None;
    for line in source.lines() {
        let line = line.trim();
        if let Some(value) = quoted_value(line, "id") {
            id = Some(value);
        } else if let Some(value) = quoted_value(line, "patron") {
            if let Some(id) = id.take() {
                patterns.insert(id, value);
            }
        }
    }
    patterns
}

fn quoted_value(line: &str, key: &str) -> Option<String> {
    let rest = line.strip_prefix(key)?.trim_start().strip_prefix('=')?;
    let rest = rest.trim().strip_prefix('"')?;
    rest.split('"').next().map(str::to_owned)
}

fn segment_violations(source: &str, patterns: &BTreeMap<String, String>) -> Vec<String> {
    let mut errors = Vec::new();
    for (function, id) in registered_handlers(source) {
        let Some(pattern) = patterns.get(&id) else {
            continue;
        };
        let params: Vec<usize> = pattern
            .trim_matches('/')
            .split('/')
            .enumerate()
            .filter(|(_, segment)| segment.starts_with(':'))
            .map(|(index, _)| index)
            .collect();
        for index in read_segments(source, &function) {
            if !params.contains(&index) {
                errors.push(format!("{function} lee {index} de {pattern}"));
            }
        }
    }
    errors
}

/// `register(&mut handlers, "id", app…, funcion)` -> `(funcion, id)`.
fn registered_handlers(source: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for block in source.split("register(").skip(1) {
        let Some(end) = block.find(");") else {
            continue;
        };
        let block = &block[..end];
        let mut parts = block.split(',').map(str::trim);
        let _handlers = parts.next();
        let Some(id) = parts.next().and_then(|value| {
            value
                .trim()
                .strip_prefix('"')
                .and_then(|value| value.split('"').next())
        }) else {
            continue;
        };
        let _app = parts.next();
        let Some(function) = parts.next() else {
            continue;
        };
        let function = function.trim().trim_end_matches(',').trim();
        if !function.is_empty() {
            found.push((function.to_owned(), id.to_owned()));
        }
    }
    found
}

/// Indices que la funcion `name` pasa a `path_segment`.
fn read_segments(source: &str, name: &str) -> Vec<usize> {
    let needle = format!("\nfn {name}(");
    let Some(start) = source.find(&needle) else {
        return Vec::new();
    };
    let body = &source[start + 1..];
    let end = body[1..]
        .find("\nfn ")
        .map(|at| at + 1)
        .unwrap_or(body.len());
    let body = &body[..end];

    let mut indices = Vec::new();
    for fragment in body.split("path_segment(&request,").skip(1) {
        let digits: String = fragment
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if let Ok(index) = digits.parse() {
            indices.push(index);
        }
    }
    indices
}

fn main() {
    match env::args().nth(1).as_deref() {
        Some("verificar-contextos") => {
            if let Err(error) = verify_contexts() {
                eprintln!("[xtask] {error}");
                std::process::exit(1);
            }
            println!("[xtask] no hay dependencias entre ctx-*");
            if let Err(error) = verify_route_segments() {
                eprintln!("[xtask] {error}");
                std::process::exit(1);
            }
            println!("[xtask] los handlers leen el segmento correcto del path");
        }
        _ => {
            eprintln!("Uso: cargo run -p xtask -- verificar-contextos");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_context_dependency_on_another_context() {
        let metadata: Metadata = serde_json::from_str(
            r#"{
                "packages": [
                    {"name":"ctx-a","dependencies":[{"name":"ctx-b"}]},
                    {"name":"ctx-b","dependencies":[]}
                ]
            }"#,
        )
        .unwrap();

        assert_eq!(violations(&metadata), vec!["ctx-a -> ctx-b"]);
    }

    #[test]
    fn allows_contexts_to_depend_on_kernel_or_app() {
        let metadata: Metadata = serde_json::from_str(
            r#"{
                "packages": [
                    {"name":"ctx-a","dependencies":[{"name":"mana-kernel"}]},
                    {"name":"mana-app","dependencies":[{"name":"ctx-a"}]}
                ]
            }"#,
        )
        .unwrap();

        assert!(violations(&metadata).is_empty());
    }

    #[test]
    fn rejects_motores_dependency_on_a_context() {
        let metadata: Metadata = serde_json::from_str(
            r#"{
                "packages": [
                    {"name":"mana-motores","dependencies":[{"name":"ctx-vigilancia"}]}
                ]
            }"#,
        )
        .unwrap();

        assert_eq!(
            violations(&metadata),
            vec!["mana-motores -> ctx-vigilancia"]
        );
    }
}

#[cfg(test)]
mod rutas_tests {
    use super::*;

    const RUTAS: &str = r#"
[[ruta]]
id = "alerts.update.patch"
metodo = "PATCH"
patron = "/api/v1/alerts/:alertId"
sirve = "rust"
"#;

    fn patterns() -> BTreeMap<String, String> {
        route_patterns(RUTAS)
    }

    #[test]
    fn accepts_a_handler_that_reads_the_parameter() {
        let source = r#"
pub fn handlers() {
    register(&mut handlers, "alerts.update.patch", app.clone(), transition_alert);
}

fn transition_alert(app: Arc<AppState>, request: Request<Body>) -> HandlerFuture {
    let alert_id = path_segment(&request, 3).to_owned();
}
"#;
        assert!(segment_violations(source, &patterns()).is_empty());
    }

    /// El bug real de F7: leia el literal `"alerts"` en vez del identificador, y
    /// las cinco rutas de alerta respondian 404.
    #[test]
    fn rejects_a_handler_that_reads_a_literal_segment() {
        let source = r#"
pub fn handlers() {
    register(&mut handlers, "alerts.update.patch", app.clone(), transition_alert);
}

fn transition_alert(app: Arc<AppState>, request: Request<Body>) -> HandlerFuture {
    let alert_id = path_segment(&request, 2).to_owned();
}
"#;
        let errors = segment_violations(source, &patterns());
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("transition_alert"));
    }
}
