//! Gives the data of a program its place in memory: what the code that can run refers to, right after the stack, and the
//! heap behind it. The linker says where the program has addresses.

use crate::prune::prune;
use crate::stacks::Stacks;
use crate::wasm_ir::{DataSeg, FuncIr, Inst, WasmModule};
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use wasmparser::{KnownCustom, Linking, Parser, Payload, RelocationType, SymbolInfo};

/// Room on the program's stack for functions that call themselves. They check it.
const RECURSION: u32 = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Symbol {
    Func(u32),
    Data { size: u32 },
    HeapBase,
    Other,
}

/// An address in the program.
#[derive(Clone, Copy, Debug)]
struct Link {
    symbol: usize,
    addend: i64,
}

/// What the linker tells about addresses, by where they are in the file.
#[derive(Default)]
struct Links {
    symbols: Vec<Symbol>,
    code: HashMap<u32, Link>,
    data: BTreeMap<u32, Link>,
}

fn read_links(wasm: &[u8]) -> Result<Option<Links>> {
    let mut links = Links::default();
    let mut starts = BTreeMap::new();
    let mut found = false;
    for payload in Parser::new(0).parse_all(wasm) {
        match payload? {
            Payload::CodeSectionStart { range, .. } => {
                starts.insert(true, range.start);
            }
            Payload::DataSection(reader) => {
                starts.insert(false, reader.range().start);
            }
            Payload::CustomSection(section) => match section.as_known() {
                KnownCustom::Linking(linking) => {
                    for part in linking.subsections() {
                        let Linking::SymbolTable(table) = part? else {
                            continue;
                        };
                        for symbol in table {
                            links.symbols.push(match symbol? {
                                SymbolInfo::Func { index, .. } => Symbol::Func(index),
                                SymbolInfo::Data {
                                    name: "__heap_base",
                                    ..
                                } => Symbol::HeapBase,
                                SymbolInfo::Data {
                                    symbol: Some(data), ..
                                } => Symbol::Data { size: data.size },
                                _ => Symbol::Other,
                            });
                        }
                    }
                }
                KnownCustom::Reloc(relocs) => {
                    let code = match section.name() {
                        "reloc.CODE" => true,
                        "reloc.DATA" => false,
                        _ => continue,
                    };
                    found = true;
                    let start = *starts
                        .get(&code)
                        .context("addresses of a missing section")?
                        as u32;
                    for entry in relocs.entries() {
                        let entry = entry?;
                        use RelocationType::*;
                        if !matches!(
                            entry.ty,
                            MemoryAddrLeb
                                | MemoryAddrSleb
                                | MemoryAddrI32
                                | TableIndexSleb
                                | TableIndexI32
                        ) {
                            continue;
                        }
                        let link = Link {
                            symbol: entry.index as usize,
                            addend: entry.addend,
                        };
                        let at = start + entry.offset;
                        if code {
                            links.code.insert(at, link);
                        } else {
                            links.data.insert(at, link);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    Ok(found.then_some(links))
}

/// The address that an instruction has as its operand, and where that is in the file.
pub(crate) fn operand(inst: &mut Inst, place: u32) -> Option<(u32, Operand<'_>)> {
    match inst {
        Inst::Const { value, .. } => Some((place + 1, Operand::Value(value))),
        // Before the offset is a byte with the alignment.
        Inst::Load { offset, .. } | Inst::Store { offset, .. } => {
            Some((place + 2, Operand::Offset(offset)))
        }
        _ => None,
    }
}

pub(crate) enum Operand<'a> {
    Value(&'a mut u64),
    Offset(&'a mut u32),
}

impl Operand<'_> {
    fn get(&self) -> u32 {
        match self {
            Operand::Value(value) => **value as u32,
            Operand::Offset(offset) => **offset,
        }
    }

    fn set(&mut self, to: u32) {
        match self {
            Operand::Value(value) => **value = u64::from(to),
            Operand::Offset(offset) => **offset = to,
        }
    }
}

/// What the program can reach from its exports.
#[derive(Default)]
struct Reached {
    funcs: BTreeSet<u32>,
    /// The functions whose address the program has.
    in_table: BTreeSet<u32>,
    /// Where each symbol with data was.
    data: BTreeMap<usize, u32>,
}

impl Reached {
    fn of(module: &WasmModule, links: &Links) -> Result<Reached> {
        let mut out = Reached::default();
        let mut funcs: Vec<u32> = module.exports.values().copied().collect();
        funcs.extend(module.start_func);
        let mut data: Vec<(u32, u32)> = Vec::new();
        loop {
            let mut links_found: Vec<(Link, u32)> = Vec::new();
            if let Some(func) = funcs.pop() {
                if !out.funcs.insert(func) {
                    continue;
                }
                let ir = &module.funcs[func as usize];
                for (inst, place) in ir.insts.iter().zip(&ir.places) {
                    if let Inst::Call { func, .. } = inst {
                        funcs.push(*func);
                    }
                    let mut inst = inst.clone();
                    if let Some((at, operand)) = operand(&mut inst, *place)
                        && let Some(link) = links.code.get(&at)
                    {
                        links_found.push((*link, operand.get()));
                    }
                }
            } else if let Some((address, size)) = data.pop() {
                for seg in &module.data {
                    let end = seg.offset + seg.bytes.len() as u32;
                    let (from, to) = (address.max(seg.offset), (address + size).min(end));
                    if from < to {
                        let at = seg.place + from - seg.offset;
                        for (at, link) in links.data.range(at..at + to - from) {
                            let i = (at - seg.place) as usize;
                            let bytes = seg
                                .bytes
                                .get(i..i + 4)
                                .context("an address outside its data")?;
                            let value =
                                u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                            links_found.push((*link, value));
                        }
                    }
                }
            } else {
                return Ok(out);
            }
            for (link, value) in links_found {
                match links.symbols.get(link.symbol) {
                    Some(Symbol::Func(func)) => {
                        out.in_table.insert(*func);
                        funcs.push(*func);
                    }
                    Some(Symbol::Data { size }) => {
                        let address = (i64::from(value) - link.addend) as u32;
                        if out.data.insert(link.symbol, address).is_none() {
                            data.push((address, *size));
                        }
                    }
                    Some(Symbol::HeapBase) => {}
                    other => anyhow::bail!("an address of something unknown: {other:?}"),
                }
            }
        }
    }
}

/// A part of the memory, which keeps its contents and gets another address.
struct Part {
    from: u32,
    size: u32,
    to: u32,
}

/// Puts the data in `reached` behind a stack that ends at `stack`. Returns its parts and where they end.
fn arrange(links: &Links, reached: &Reached, stack: u32) -> (Vec<Part>, u32) {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for (symbol, from) in &reached.data {
        if let Symbol::Data { size } = links.symbols[*symbol] {
            ranges.push((*from, from + size.max(1)));
        }
    }
    ranges.sort_unstable();
    let mut parts: Vec<Part> = Vec::new();
    for (from, to) in ranges {
        match parts.last_mut() {
            // Texts can share bytes.
            Some(last) if from < last.from + last.size => last.size = last.size.max(to - last.from),
            _ => parts.push(Part {
                from,
                size: to - from,
                to: 0,
            }),
        }
    }
    // The strictest alignment first, so that no gaps are needed.
    let align = |part: &Part| 1 << part.from.trailing_zeros().min(3);
    parts.sort_by_key(|part| std::cmp::Reverse(align(part)));
    let mut end = stack;
    for part in &mut parts {
        let align: u32 = align(part);
        part.to = end.next_multiple_of(align);
        end = part.to + part.size;
    }
    parts.sort_by_key(|part| part.from);
    (parts, end.next_multiple_of(8))
}

/// Reads `wasm` without what cannot run. When the linker left its notes in the file, the data that only such code needs
/// goes too, and the stack is as long as the program needs it.
pub(crate) fn load(wasm: &[u8]) -> Result<WasmModule> {
    let mut module = WasmModule::parse(wasm)?;
    prune(&mut module);
    let Some(links) = read_links(wasm)? else {
        return Ok(module);
    };
    let reached = Reached::of(&module, &links)?;
    for (f, func) in module.funcs.iter_mut().enumerate() {
        if !reached.funcs.contains(&(f as u32)) {
            let params = module.sigs[func.sig_idx as usize].params.len();
            func.vars.truncate(params);
            func.homes.truncate(params);
            *func = FuncIr {
                insts: Vec::new(),
                places: Vec::new(),
                values: 0,
                ..func.clone()
            };
        }
    }
    for entry in &mut module.table {
        *entry = entry.filter(|f| reached.in_table.contains(f));
    }
    let top = module.stack_top().context("the program has no stack")? as u32;
    let stacks = Stacks::of(&module)?;
    let recursion = if stacks.recurses() { RECURSION } else { 0 };
    let stack = (stacks.program() + recursion).next_multiple_of(16);
    ensure!(
        stack <= top,
        "the game's functions need {stack} bytes of stack at the deepest call, and {top} is the most"
    );
    let (parts, end) = arrange(&links, &reached, stack);
    let moved = |link: &Link, value: u32| -> Option<u32> {
        if links.symbols[link.symbol] == Symbol::HeapBase {
            return Some((i64::from(end) + link.addend) as u32);
        }
        let from = reached.data.get(&link.symbol)?;
        let part = &parts[parts.partition_point(|p| p.from <= *from) - 1];
        Some(value.wrapping_sub(part.from).wrapping_add(part.to))
    };
    for func in &mut module.funcs {
        for (inst, place) in func.insts.iter_mut().zip(&func.places) {
            if let Some((at, mut operand)) = operand(inst, *place)
                && let Some(link) = links.code.get(&at)
                && let Some(to) = moved(link, operand.get())
            {
                operand.set(to);
            }
        }
    }
    for seg in &mut module.data {
        for (at, link) in links
            .data
            .range(seg.place..seg.place + seg.bytes.len() as u32)
        {
            let i = (at - seg.place) as usize;
            let bytes = &mut seg.bytes[i..i + 4];
            let value = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            if let Some(to) = moved(link, value) {
                bytes.copy_from_slice(&to.to_le_bytes());
            }
        }
    }
    let mut memory = vec![0; (end - stack) as usize];
    for part in &parts {
        for seg in &module.data {
            let from = part.from.max(seg.offset);
            let to = (part.from + part.size).min(seg.offset + seg.bytes.len() as u32);
            if from < to {
                let bytes = &seg.bytes[(from - seg.offset) as usize..(to - seg.offset) as usize];
                let at = (part.to + from - part.from - stack) as usize;
                memory[at..at + bytes.len()].copy_from_slice(bytes);
            }
        }
    }
    module.data = vec![DataSeg {
        offset: stack,
        bytes: memory,
        place: 0,
    }];
    module.globals[0].init = u64::from(stack);
    module.heap_base = Some(end);
    Ok(module)
}
