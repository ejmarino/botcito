//! Runs the code of a plugin: a WebAssembly module with nothing to import, so
//! it can only compute, and with limits on the work and the memory of each call.
//! See design D1 and D4 of `openspec/changes/interaction-plugins`.

use super::Play;
use super::guard::MAX_SHAPES;
use crate::i18n::Message;
use action_plugin::{Drawing, Input, Start, Step, abi};
use std::sync::OnceLock;
use wasmi::{
    Config, Engine, Error, Instance, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, TrapCode, TypedFunc, WasmParams, WasmResults,
};

/// Work that one call may do, about 10 ms. A normal step needs 0.03 ms.
pub const FUEL: u64 = 20_000_000;
const MAX_MEMORY: usize = 16 << 20;
/// Biggest `plugin.wasm`.
pub const MAX_CODE: u64 = 4 << 20;
const EXPORTS: [(&str, usize, usize); 5] = [
    ("botcito_api", 0, 1),
    ("botcito_alloc", 1, 1),
    ("botcito_start", 2, 0),
    ("botcito_tick", 1, 1),
    ("botcito_draw", 1, 1),
];

/// Why the code of a plugin can't be used.
#[derive(Debug, Clone, PartialEq)]
pub enum CodeProblem {
    Invalid(String),
    /// It asks for something from outside.
    Imports(String),
    /// A function (or the memory) that is not there, or is different.
    Missing(&'static str),
}

impl CodeProblem {
    pub fn message(&self) -> Message {
        match self {
            CodeProblem::Invalid(error) => Message::new("plugin_error.code").arg("error", error),
            CodeProblem::Imports(name) => Message::new("plugin_error.imports").arg("name", name),
            CodeProblem::Missing(name) => Message::new("plugin_error.export").arg("name", name),
        }
    }
}

/// Why a running plugin was stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// It went over the limit of work.
    TooSlow,
    Crashed(String),
    /// It returned something that makes no sense.
    Answer(&'static str),
    /// An animation action that nobody has.
    Action(String),
}

impl Failure {
    pub fn message(&self) -> Message {
        match self {
            Failure::TooSlow => Message::new("plugin_failure.too_slow"),
            Failure::Crashed(error) => Message::new("plugin_failure.crashed").arg("error", error),
            Failure::Answer(what) => Message::new("plugin_failure.answer").arg("what", what),
            Failure::Action(name) => Message::new("plugin_failure.action").arg("name", name),
        }
    }
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        match e.as_trap_code() {
            Some(TrapCode::OutOfFuel) => Failure::TooSlow,
            _ => Failure::Crashed(short(&e)),
        }
    }
}

/// The first line of an error, without taking over the window.
fn short(e: &Error) -> String {
    let text = e.to_string();
    text.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(160)
        .collect()
}

fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let mut config = Config::default();
        config
            .consume_fuel(true)
            .ignore_custom_sections(true)
            .wasm_multi_memory(false);
        Engine::new(&config)
    })
}

/// The checked code of a plugin. Nothing of it has run yet.
#[derive(Debug, Clone)]
pub struct Code(Module);

impl Code {
    pub fn check(wasm: &[u8]) -> Result<Code, CodeProblem> {
        let module = Module::new(engine(), wasm).map_err(|e| CodeProblem::Invalid(short(&e)))?;
        if let Some(import) = module.imports().next() {
            let name = format!("{}.{}", import.module(), import.name());
            return Err(CodeProblem::Imports(name.chars().take(80).collect()));
        }
        let has_memory = module
            .get_export("memory")
            .is_some_and(|e| e.memory().is_some());
        if !has_memory {
            return Err(CodeProblem::Missing("memory"));
        }
        for (name, params, results) in EXPORTS {
            let all_i32 = |list: &[wasmi::ValType], n: usize| {
                list.len() == n && list.iter().all(|t| *t == wasmi::ValType::I32)
            };
            let ok = module.get_export(name).is_some_and(|e| {
                e.func()
                    .is_some_and(|f| all_i32(f.params(), params) && all_i32(f.results(), results))
            });
            if !ok {
                return Err(CodeProblem::Missing(name));
            }
        }
        Ok(Code(module))
    }

    /// Runs the plugin up to its start.
    pub fn start(&self, start: &Start) -> Result<Running, Failure> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(MAX_MEMORY)
            .memories(1)
            .instances(1)
            .tables(4)
            .table_elements(100_000)
            .build();
        let mut store = Store::new(engine(), limits);
        store.limiter(|limits| limits);
        store.set_fuel(FUEL)?;
        let instance = Linker::new(engine()).instantiate_and_start(&mut store, &self.0)?;
        let memory = instance
            .get_memory(&store, "memory")
            .ok_or(Failure::Answer("memory"))?;
        let api = func::<(), u32>(&instance, &store, "botcito_api")?;
        let alloc = func::<u32, u32>(&instance, &store, "botcito_alloc")?;
        let begin = func::<(u32, u32), ()>(&instance, &store, "botcito_start")?;
        let tick = func(&instance, &store, "botcito_tick")?;
        let draw = func(&instance, &store, "botcito_draw")?;
        let mut run = Running {
            store,
            memory,
            tick,
            draw,
            input: 0,
            view: 0,
            records: Vec::new(),
        };
        if run.call(&api, ())? != abi::API {
            return Err(Failure::Answer("botcito_api"));
        }
        let json = serde_json::to_vec(start).map_err(|e| Failure::Crashed(e.to_string()))?;
        let at = run.call(&alloc, json.len() as u32)?;
        run.write(at, &json)?;
        run.input = run.call(&alloc, abi::INPUT_SIZE as u32)?;
        run.view = run.call(&alloc, abi::VIEW_SIZE as u32)?;
        run.call(&begin, (at, json.len() as u32))?;
        Ok(run)
    }
}

fn func<P: WasmParams, R: WasmResults>(
    instance: &Instance,
    store: &Store<StoreLimits>,
    name: &str,
) -> Result<TypedFunc<P, R>, Failure> {
    Ok(instance.get_typed_func(store, name)?)
}

/// A plugin in the middle of an interaction.
pub struct Running {
    store: Store<StoreLimits>,
    memory: Memory,
    tick: TypedFunc<u32, u32>,
    draw: TypedFunc<u32, u32>,
    /// Places in its memory for what each call receives.
    input: u32,
    view: u32,
    records: Vec<u8>,
}

impl Running {
    /// Each call starts with all of its limit.
    fn call<P: WasmParams, R: WasmResults>(
        &mut self,
        f: &TypedFunc<P, R>,
        params: P,
    ) -> Result<R, Failure> {
        self.store.set_fuel(FUEL)?;
        Ok(f.call(&mut self.store, params)?)
    }

    fn write(&mut self, at: u32, bytes: &[u8]) -> Result<(), Failure> {
        self.memory
            .write(&mut self.store, at as usize, bytes)
            .map_err(|_| Failure::Answer("botcito_alloc"))
    }

    fn read<const N: usize>(&self, at: u32, what: &'static str) -> Result<[u8; N], Failure> {
        let mut out = [0; N];
        self.memory
            .read(&self.store, at as usize, &mut out)
            .map_err(|_| Failure::Answer(what))?;
        Ok(out)
    }

    /// Work done by the last call, in the units of the limit.
    #[cfg(test)]
    pub fn used(&self) -> u64 {
        FUEL - self.store.get_fuel().unwrap()
    }
}

impl Play for Running {
    fn tick(&mut self, input: &Input) -> Result<Step, Failure> {
        self.write(self.input, &abi::write_input(input))?;
        let tick = self.tick;
        let at = self.call(&tick, self.input)?;
        let step = self.read(at, "botcito_tick")?;
        let (step, name, len) = abi::read_step(&step).ok_or(Failure::Answer("end"))?;
        if len > abi::MAX_ACTION {
            return Err(Failure::Answer("action"));
        }
        let mut action = vec![0; len as usize];
        self.memory
            .read(&self.store, name as usize, &mut action)
            .map_err(|_| Failure::Answer("action"))?;
        let action = String::from_utf8(action).map_err(|_| Failure::Answer("action"))?;
        Ok(Step {
            action: action.into(),
            ..step
        })
    }

    fn draw(&mut self, time: f64, scale: f32) -> Result<Drawing, Failure> {
        self.write(self.view, &abi::write_view(time, scale))?;
        let draw = self.draw;
        let at = self.call(&draw, self.view)?;
        let (records, count) = abi::read_list(&self.read(at, "botcito_draw")?);
        if count as usize > MAX_SHAPES {
            return Err(Failure::Answer("shapes"));
        }
        self.records.resize(count as usize * abi::RECORD_SIZE, 0);
        self.memory
            .read(&self.store, records as usize, &mut self.records)
            .map_err(|_| Failure::Answer("botcito_draw"))?;
        abi::read_shapes(&self.records).ok_or(Failure::Answer("shapes"))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::interactions::guard::tests::start_on;
    use crate::monitors::testing::owner;

    /// A plugin in WebAssembly text, with `parts` instead of the usual ones.
    /// Alone, it answers with a step and a list of zeros.
    pub fn wat(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut usual = [
            ("import", ""),
            ("memory", r#"(memory (export "memory") 2)"#),
            (
                "api",
                r#"(func (export "botcito_api") (result i32) i32.const 1)"#,
            ),
            (
                "alloc",
                r#"(func (export "botcito_alloc") (param i32) (result i32) i32.const 4096)"#,
            ),
            (
                "start",
                r#"(func (export "botcito_start") (param i32 i32))"#,
            ),
            (
                "tick",
                r#"(func (export "botcito_tick") (param i32) (result i32) i32.const 1024)"#,
            ),
            (
                "draw",
                r#"(func (export "botcito_draw") (param i32) (result i32) i32.const 2048)"#,
            ),
        ];
        for (name, text) in parts {
            usual.iter_mut().find(|p| p.0 == *name).unwrap().1 = text;
        }
        let body: String = usual.iter().map(|p| format!("{}\n", p.1)).collect();
        wat::parse_str(format!("(module {body})")).unwrap()
    }

    /// A function that does not return what it should, in place of another.
    fn with(part: &str, text: &str) -> Vec<u8> {
        wat(&[(part, text)])
    }

    fn problem(wasm: &[u8]) -> CodeProblem {
        Code::check(wasm).expect_err("it is refused")
    }

    fn run(wasm: &[u8]) -> Result<Running, Failure> {
        let code = Code::check(wasm).expect("the code is accepted");
        code.start(&start_on(&owner(), [900, 800]))
    }

    const INPUT: Input = Input {
        time: 1.,
        dt: 0.008,
        cursor: (10., 10.),
        button: false,
        keys: false,
    };

    #[test]
    fn code_that_asks_for_anything_or_lacks_something_is_refused() {
        assert!(Code::check(&wat(&[])).is_ok());
        let import = r#"(import "env" "open_file" (func (param i32)))"#;
        assert_eq!(
            problem(&with("import", import)),
            CodeProblem::Imports("env.open_file".into())
        );
        // Also a memory from outside.
        let memory = r#"(import "env" "memory" (memory 1))"#;
        assert!(matches!(
            problem(&wat(&[("import", memory), ("memory", "")])),
            CodeProblem::Imports(_)
        ));
        for (part, export) in [
            ("memory", "memory"),
            ("api", "botcito_api"),
            ("alloc", "botcito_alloc"),
            ("start", "botcito_start"),
            ("tick", "botcito_tick"),
            ("draw", "botcito_draw"),
        ] {
            assert_eq!(problem(&with(part, "")), CodeProblem::Missing(export));
        }
        // The right name, with other values.
        let other = r#"(func (export "botcito_tick") (param f32) (result i32) i32.const 0)"#;
        assert_eq!(
            problem(&with("tick", other)),
            CodeProblem::Missing("botcito_tick")
        );
        // Cut short, or not WebAssembly at all.
        let good = wat(&[]);
        for bad in [&good[..good.len() - 9], &good[..20], b"MZ", b""] {
            assert!(matches!(problem(bad), CodeProblem::Invalid(_)));
        }
    }

    #[test]
    fn endless_loops_are_stopped_in_any_call() {
        let forever = "(loop br 0) unreachable";
        let part = |name: &str, kind: &str| format!("(func (export \"{name}\") {kind} {forever})");
        let begin = std::time::Instant::now();
        for (name, kind) in [
            ("api", "(result i32)"),
            ("alloc", "(param i32) (result i32)"),
            ("start", "(param i32 i32)"),
        ] {
            let text = part(&format!("botcito_{name}"), kind);
            assert_eq!(run(&with(name, &text)).err(), Some(Failure::TooSlow));
        }
        // Even before any function is called.
        let on_load = format!("(func $f {forever}) (start $f)");
        let wasm = wat(&[("import", &on_load)]);
        assert_eq!(run(&wasm).err(), Some(Failure::TooSlow));
        let kind = "(param i32) (result i32)";
        let mut p = run(&with("tick", &part("botcito_tick", kind))).unwrap();
        assert_eq!(p.tick(&INPUT), Err(Failure::TooSlow));
        // The next call has all of its time again.
        assert!(p.draw(0., 1.).is_ok());
        let mut p = run(&with("draw", &part("botcito_draw", kind))).unwrap();
        assert_eq!(p.draw(0., 1.), Err(Failure::TooSlow));
        assert!(begin.elapsed().as_secs() < 30);
    }

    #[test]
    fn crashes_come_back_as_failures() {
        for body in [
            "unreachable",
            "i32.const -8 i32.load",
            "i32.const 1 i32.const 0 i32.div_s",
            // Endless recursion.
            "local.get 0 call $again",
        ] {
            let tick =
                format!(r#"(func $again (export "botcito_tick") (param i32) (result i32) {body})"#);
            let mut p = run(&with("tick", &tick)).unwrap();
            assert!(matches!(p.tick(&INPUT), Err(Failure::Crashed(_))), "{body}");
        }
    }

    #[test]
    fn memory_stops_at_the_limit() {
        // More than allowed from the start.
        let big = r#"(memory (export "memory") 300)"#;
        assert!(matches!(
            run(&with("memory", big)).err(),
            Some(Failure::Crashed(_))
        ));
        // Growing 1 MB at a time: refused, and the program is told.
        let grow = r#"(func (export "botcito_tick") (param i32) (result i32)
            (loop $l i32.const 16 memory.grow i32.const -1 i32.ne br_if $l)
            memory.size i32.const 256 i32.gt_u if unreachable end
            i32.const 1024)"#;
        let mut p = run(&with("tick", grow)).unwrap();
        assert!(p.tick(&INPUT).is_ok());
        assert!(p.memory.size(&p.store) <= 256);
    }

    #[test]
    fn answers_outside_the_memory_or_the_rules_are_refused() {
        let returns = |name: &str, at: i64| {
            format!(r#"(func (export "{name}") (param i32) (result i32) i32.const {at})"#)
        };
        for at in [-1, 131_072 - 4, 0x7fff_ffff] {
            let mut p = run(&with("tick", &returns("botcito_tick", at))).unwrap();
            assert_eq!(p.tick(&INPUT), Err(Failure::Answer("botcito_tick")));
            let mut p = run(&with("draw", &returns("botcito_draw", at))).unwrap();
            assert!(matches!(p.draw(0., 1.), Err(Failure::Answer(_))), "{at}");
            assert_eq!(
                run(&with("alloc", &returns("botcito_alloc", at))).err(),
                Some(Failure::Answer("botcito_alloc"))
            );
        }
        // Another version of the interface.
        let api = r#"(func (export "botcito_api") (result i32) i32.const 2)"#;
        assert_eq!(
            run(&with("api", api)).err(),
            Some(Failure::Answer("botcito_api"))
        );
        // Lists: too long, with records outside, or of an unknown kind.
        let list = |at: u32, count: u32| {
            format!(
                r#"(func (export "botcito_draw") (param i32) (result i32)
                i32.const 2048 i32.const {at} i32.store
                i32.const 2052 i32.const {count} i32.store i32.const 2048)"#
            )
        };
        for (at, count) in [(8192, 2001), (8192, u32::MAX), (131_000, 5), (8192, 1)] {
            let mut p = run(&with("draw", &list(at, count))).unwrap();
            assert!(
                matches!(p.draw(0., 1.), Err(Failure::Answer(_))),
                "{at} {count}"
            );
        }
        let mut p = run(&with("draw", &list(8192, 0))).unwrap();
        assert_eq!(p.draw(0., 1.), Ok(Drawing::default()));
        // A name of an action that is too long, or outside.
        for (at, len) in [(0, 65), (131_070, 10), (-16, 4)] {
            let tick = format!(
                r#"(func (export "botcito_tick") (param i32) (result i32)
                i32.const 1044 i32.const {at} i32.store
                i32.const 1048 i32.const {len} i32.store i32.const 1024)"#
            );
            let mut p = run(&with("tick", &tick)).unwrap();
            assert_eq!(p.tick(&INPUT), Err(Failure::Answer("action")));
        }
    }

    #[test]
    fn every_problem_and_failure_has_a_text_in_every_language() {
        let s = || "x".to_string();
        for p in [
            CodeProblem::Invalid(s()),
            CodeProblem::Imports(s()),
            CodeProblem::Missing("x"),
        ] {
            p.message().check_in_every_language();
        }
        for f in [
            Failure::TooSlow,
            Failure::Crashed(s()),
            Failure::Answer("x"),
            Failure::Action(s()),
        ] {
            f.message().check_in_every_language();
        }
    }
}
