// Run with: node --test scripts/inbox.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { boardPins, clusterPictures, collection, summary } from "../studio/collections.js";
import { copiedLinks, direct, entries, isBatch, listedEntries, pictureKey, typedLinks } from "../studio/intake.js";
import { sniff } from "../studio/pictures.js";
import { Queue } from "../studio/queue.js";

const BOARD = "https://www.pinterest.com/someone/some-board/";
const CLUSTER = "https://www.cosmos.so/someone/some-cluster";
const pin = (size, name = "aabbcc") => `https://i.pinimg.com/${size}/aa/bb/cc/${name}.jpg`;
const transfer = given => ({file:given.files?.[0] ?? null, files:[], pictures:[], links:[], ...given});
const picture = (name, type = "image/png") => new File([name], name, {type, lastModified:1});

// --- boards and clusters ---

test("board and cluster addresses are told apart from pins, elements and site pages", () => {
  assert.deepEqual(collection(`${BOARD}?invite=secret#x`), {site:"pinterest", user:"someone", slug:"some-board"});
  assert.deepEqual(collection("https://uk.pinterest.com/someone/some-board"), {site:"pinterest", user:"someone", slug:"some-board"});
  assert.deepEqual(collection(CLUSTER), {site:"cosmos", user:"someone", slug:"some-cluster"});
  for (const other of [
    "https://www.pinterest.com/pin/123/", "https://www.pinterest.com/someone/", "https://www.pinterest.com/someone/_saved/",
    "https://www.pinterest.com/ideas/art/", "https://www.cosmos.so/e/123", "https://www.cosmos.so/someone",
    "https://pinterest.com.evil.test/someone/some-board/", "https://example.com/someone/some-board", "data:image/png,x", "",
  ]) assert.equal(collection(other), null, other);
});

test("a board lists its widest pictures and what the site says it holds", () => {
  const images = {"237x":{url:pin("237x"), width:237}, "564x":{url:pin("564x"), width:564}};
  const board = boardPins({data:{board:{name:"Some &amp; board", pin_count:5}, pins:[
    {id:"1", description:"A <b>bold</b>&#39;s\n title", images},
    {id:"1", images},
    {id:"2", images:{"237x":{url:"https://elsewhere.test/x.jpg", width:237}}},
    {id:"../3", images},
    null,
  ]}});
  assert.deepEqual(board, {title:"Some & board", total:5, skipped:4, items:[{key:"pinterest:1", name:"pinterest-1", label:"A bold's title", url:pin("564x")}]});
  for (const odd of [null, {}, {data:null}, {data:{board:{}, pins:{}}}]) assert.equal(boardPins(odd), null);
});

const media = name => ({url:`https://cdn.cosmos.so/${name}`});
const page = (...values) => values.map(value => `<script>(window[Symbol.for("ApolloSSRDataTransport")] ??= []).push(${value})</script>`).join("\n");
const tiles = (list, count) => `{"rehydrate":{"a":{"data":{"cluster":{"__typename":"Cluster","slug":"some-cluster","name":"Some cluster","owner":undefined,"clusterConnections":{"meta":{"count":${count}},"items":${JSON.stringify(list)}}}}}},"events":[undefined]}`;

test("a cluster page gives its own pictures only, once each", () => {
  const list = [
    {element:{id:1, media:media("one"), generatedCaption:{text:"Brackets ]})( and \"quotes\" stay, undefined too"}}},
    {element:{id:1, media:media("one")}},
    {element:{id:2, media:{url:"https://cdn.cosmos.so/film.mp4", thumbnail:media("still")}}},
    {element:{id:3, media:{url:"https://elsewhere.test/x.png"}}},
    {element:{id:4, media:media("private"), contentAccessibility:"LOCKED"}},
    null,
  ];
  const html = `<img src="https://cdn.cosmos.so/avatar">${page('{"related":{"__typename":"Cluster","slug":"other","name":"Other","cover":{"url":"https://cdn.cosmos.so/cover"}}}', tiles(list, 9))}`;
  const found = clusterPictures(html, {slug:"some-cluster"});
  assert.equal(found.title, "Some cluster");
  assert.equal(found.total, 9);
  assert.equal(found.skipped, 2);
  assert.deepEqual(found.items.map(item => [item.key, item.url]), [["cosmos:1", media("one").url], ["cosmos:2", media("still").url]]);
  assert.equal(found.items[0].label, 'Brackets ]})( and "quotes" stay, undefined too');
});

test("a page is read as data and never run", () => {
  globalThis.ran = false;
  const hostile = page('{"a":(globalThis.ran=true)}', '{"b":[}', tiles([{element:{id:1, media:media("one")}}], 1));
  assert.equal(clusterPictures(hostile, {slug:"some-cluster"}).items.length, 1);
  assert.equal(globalThis.ran, false);
  for (const other of ["", "<html>", page('{"a":1}'), page('{"never":["closed"'), 'ApolloSSRDataTransport.push({"a":"open']) assert.equal(clusterPictures(other, {slug:"x"}), null);
});

test("the note on a collection never claims more than was listed", () => {
  const listed = count => Array.from({length:count}, (_, i) => ({key:i}));
  const note = (site, found) => summary({site, slug:"some%20board"}, {title:"Board", skipped:0, ...found});
  assert.deepEqual(note("pinterest", {items:listed(14), total:14}), {text:"14 of 14 from Board.", partial:false});
  assert.deepEqual(note("pinterest", {items:listed(49), total:50}),
    {text:"49 of 50 from Board. Pinterest shared part of this board. Paste links for the rest.", partial:true});
  assert.match(note("cosmos", {items:listed(32), total:80}).text, /^32 of 80 .*first page/);
  assert.deepEqual(note("cosmos", {items:listed(3), total:null, title:""}), {text:"3 listed in some board. There may be more.", partial:true});
  assert.deepEqual(note("pinterest", {items:listed(3), skipped:1, total:4}), {text:"3 of 4 from Board. 1 had no picture to read.", partial:true});
  assert.equal(note("pinterest", {items:listed(5), total:4}).text, "5 listed in Board.");
});

// --- what goes where ---

test("one picture goes to the editor and several go to the Library", () => {
  const file = picture("a.png");
  assert.equal(isBatch(transfer({files:[file]})), false);
  assert.equal(isBatch(transfer({pictures:[[pin("736x")]], links:["https://a.example/page"]})), false);
  assert.equal(isBatch(transfer({links:["https://www.pinterest.com/pin/123/"]})), false);
  assert.equal(isBatch(transfer({files:[file], links:[BOARD]})), false);
  assert.equal(isBatch(transfer({files:[file, picture("b.png")]})), true);
  assert.equal(isBatch(transfer({links:[BOARD]})), true);
  assert.equal(isBatch(transfer({pictures:[[pin("236x")], [pin("236x", "other")]], links:[CLUSTER]})), true);
  assert.equal(isBatch(transfer({links:["https://a.example/1.png", "https://a.example/2.png"]})), true);
  assert.equal(isBatch(transfer({pictures:[[pin("736x")], [pin("736x", "other")]]})), true);
});

test("a mixed list becomes pictures and collections, each once", () => {
  const found = entries(transfer({links:["https://a.example/1.png", BOARD, BOARD.toUpperCase().replace("HTTPS", "https"), CLUSTER, "https://www.pinterest.com/pin/123/"]}));
  assert.deepEqual(found.collections.map(where => where.site), ["pinterest", "cosmos"]);
  assert.deepEqual(found.entries.map(entry => entry.name), ["1", "pinterest-123"].map((name, i) => i ? name : found.entries[0].name));
  assert.ok(found.entries[1].keys.includes("pinterest:123"));
});

test("files that are not pictures are counted, not added", () => {
  const found = entries(transfer({files:[picture("a.png"), picture("b.HEIC", ""), picture("notes.txt", "text/plain")]}));
  assert.deepEqual([found.entries.length, found.skipped], [2, 1]);
  assert.deepEqual(entries(transfer({files:[picture("notes.txt", "text/plain")]})), {entries:[], collections:[], skipped:1});
});

test("sizes of one picture share a key, different pictures do not", () => {
  assert.equal(pictureKey(pin("236x")), pictureKey(pin("originals")));
  assert.notEqual(pictureKey(pin("236x")), pictureKey(pin("236x", "other")));
  assert.equal(pictureKey("https://cdn.cosmos.so/one?format=webp&w=400"), pictureKey("https://cdn.cosmos.so/one"));
  assert.notEqual(pictureKey("https://a.example/p?id=1"), pictureKey("https://a.example/p?id=2"));
  const [listed] = listedEntries({items:[{key:"pinterest:1", name:"pinterest-1", label:"", url:pin("564x")}]});
  assert.deepEqual(listed.keys, ["pinterest:1", pictureKey(pin("236x"))]);
});

test("a typed list takes lines, spaces, commas and addresses without https", () => {
  assert.deepEqual(typedLinks(`${BOARD}\n<${CLUSTER}>, https://a.example/w_1,h_2/p.png,https://a.example/q.png\ncosmos.so/someone/other notes`),
    [BOARD, CLUSTER, "https://a.example/w_1,h_2/p.png", "https://a.example/q.png", "https://cosmos.so/someone/other"]);
  assert.deepEqual(typedLinks("just some words, v1.2/3"), []);
});

test("the clipboard option passes on picture links and nothing else", () => {
  assert.deepEqual(copiedLinks(` ${pin("736x")}\n${CLUSTER} `), [pin("736x"), CLUSTER]);
  assert.deepEqual(copiedLinks("https://a.example/photo.png"), ["https://a.example/photo.png"]);
  for (const other of [
    "hunter2", "https://a.example/account", `look at ${pin("736x")}`, "https://a.example/photo.png?token=abc",
    "http://localhost/photo.png", "data:image/png;base64,AAAA", "",
  ]) assert.deepEqual(copiedLinks(other), [], other);
  // Other sites are then read directly, not through the shared proxy.
  const [entry] = entries(transfer({links:["https://a.example/photo.png"]})).entries;
  assert.deepEqual(direct(entry).steps.map(step => step.kind), ["lookup"]);
});

test("pictures are recognised by their bytes", () => {
  const bytes = text => Uint8Array.from(text, c => c.charCodeAt(0));
  const samples = {
    "image/png":"\x89PNG\r\n\x1a\n", "image/jpeg":"\xff\xd8\xff\xe0", "image/webp":"RIFF\0\0\0\0WEBPVP8 ", "image/gif":"GIF89a",
    "image/avif":"\0\0\0\x20ftypavif", "image/heic":"\0\0\0\x20ftypheic", "image/svg+xml":'<?xml version="1.0"?>\n<svg xmlns="x">',
    "":"<!doctype html><svg>",
  };
  for (const [type, text] of Object.entries(samples)) assert.equal(sniff(bytes(text)), type);
});

// --- the queue ---

const tick = () => new Promise(resolve => setTimeout(resolve, 0));
const entry = (name, more) => ({keys:[name], name, label:"", source:"", steps:[{kind:"page", url:`https://a.example/${name}`}], ...more});
const copy = record => ({...record, steps:[...record.steps], keys:[...record.keys]});

// `gates` holds each picture being read until the test settles it.
function setup({limits, records = new Map(), collect} = {}) {
  const gates = new Map(), aborted = [];
  const store = {
    all:async () => [...records.values()].map(copy),
    put:async items => { for (const item of items) records.set(item.id, copy(item)); },
    delete:async ids => { for (const id of ids) records.delete(id); },
  };
  const load = (item, signal) => new Promise((resolve, reject) => {
    gates.set(item.name, {
      ok:(hash = item.name, size = 10) => resolve({blob:{size}, thumb:null, width:1, height:1, hash, name:item.name}),
      fail:words => reject(new Error(words)),
    });
    signal.addEventListener("abort", () => { aborted.push(item.name); reject(signal.reason); }, {once:true});
  });
  const queue = new Queue({store, load, collect, limits});
  const settle = async (name, how = "ok", ...rest) => { gates.get(name)[how](...rest); await tick(); };
  const states = () => Object.fromEntries(queue.items.map(item => [item.name, item.state]));
  return {queue, gates, aborted, records, store, settle, states};
}

test("no more than the allowed number are read at once, in order", async () => {
  const {queue, gates, settle, states} = setup({limits:{lanes:2}});
  queue.add(["a", "b", "c"].map(name => entry(name)));
  await tick();
  assert.deepEqual([...gates.keys()], ["a", "b"]);
  assert.deepEqual(states(), {a:"loading", b:"loading", c:"queued"});
  await settle("b");
  assert.deepEqual([...gates.keys()], ["a", "b", "c"]);
  assert.deepEqual([queue.progress.done, queue.progress.total], [1, 3]);
  await settle("a");
  await settle("c");
  assert.equal(queue.progress.active, false);
  assert.deepEqual(queue.items.map(item => item.name), ["a", "b", "c"]);
});

test("the same source is added once and the same bytes are kept once", async () => {
  const {queue, settle, states, records} = setup();
  let repeats = 0;
  queue.addEventListener("duplicate", () => { repeats += 1; });
  assert.deepEqual(queue.add([entry("a"), entry("a"), entry("b")]), {added:2, duplicates:1, over:0});
  await settle("a", "ok", "same");
  await settle("b", "ok", "same");
  assert.deepEqual(states(), {a:"ready"});
  assert.equal(repeats, 1);
  assert.equal(records.size, 1);
  // The second address is remembered, so it is not fetched again.
  assert.equal(queue.add([entry("b")]).duplicates, 1);
});

test("a failure keeps its reason, and retrying or adding again tries once more", async () => {
  const {queue, gates, settle, states} = setup();
  queue.add([entry("a"), entry("b")]);
  await settle("a", "fail", "Blocked.");
  await settle("b", "fail", "Blocked.");
  assert.equal(queue.items[0].error, "Blocked.");
  gates.clear();
  queue.retry(queue.items[0].id);
  assert.deepEqual([...gates.keys()], ["a"]);
  await settle("a");
  assert.deepEqual(queue.add([entry("b")]), {added:1, duplicates:0, over:0});
  await settle("b");
  assert.deepEqual(states(), {a:"ready", b:"ready"});
});

test("cancel stops what runs and waits, keeps what is ready, and can be retried", async () => {
  const {queue, gates, aborted, settle, states} = setup({limits:{lanes:1}});
  queue.add(["a", "b", "c"].map(name => entry(name)));
  await settle("a");
  queue.cancel();
  await tick();
  assert.deepEqual(aborted, ["b"]);
  assert.deepEqual(states(), {a:"ready", b:"cancelled", c:"cancelled"});
  assert.equal(queue.progress.active, false);
  queue.retry();
  await settle("b");
  await settle("c");
  assert.deepEqual(states(), {a:"ready", b:"ready", c:"ready"});
  assert.equal(gates.size, 3);
});

test("a picture that takes too long gives up its place", async () => {
  const {queue, states} = setup({limits:{lanes:1, itemMs:20}});
  queue.add([entry("a")]);
  await new Promise(resolve => queue.addEventListener("change", () => { if (!queue.progress.active) resolve(); }));
  assert.deepEqual(states(), {a:"failed"});
  assert.equal(queue.items[0].error, "That took too long.");
});

test("limits on number and size leave the rest out and say so", async () => {
  const {queue, settle, states} = setup({limits:{items:2, bytes:15}});
  assert.deepEqual(queue.add(["a", "b", "c"].map(name => entry(name))), {added:2, duplicates:0, over:1});
  await settle("a");
  await settle("b");
  assert.deepEqual(states(), {a:"ready", b:"failed"});
  assert.match(queue.items[1].error, /^The Library is full/);
});

test("removing can be undone once, and not into a duplicate", async () => {
  const {queue, settle, states, records} = setup();
  queue.add([entry("a"), entry("b")]);
  await settle("a");
  await settle("b");
  const [a, b] = queue.items;
  queue.remove([a.id]);
  queue.remove([b.id]); // The first removal is now final.
  assert.deepEqual([states(), queue.undoable], [{}, 1]);
  await tick();
  assert.equal(records.has(a.id), false);
  assert.deepEqual(queue.undo(), [b.id]);
  assert.deepEqual(states(), {b:"ready"});
  queue.clear();
  queue.add([entry("b")]);
  assert.deepEqual(queue.undo(), []);
  assert.deepEqual(states(), {b:"loading"});
});

test("a reload keeps pictures, drops removed ones and carries on with the rest", async () => {
  const first = setup({limits:{lanes:2}});
  await first.queue.open();
  const file = {...entry("local"), steps:[{kind:"file", file:picture("local.png")}]};
  first.queue.add([entry("ready"), entry("gone"), entry("waiting"), file]);
  await first.settle("ready");
  await first.settle("gone");
  first.queue.remove([first.queue.items.find(item => item.name === "gone").id]);
  await tick();

  const again = setup({records:new Map([...first.records].map(([id, record]) => [id, copy(record)]))});
  await again.queue.open();
  await tick();
  assert.deepEqual(again.states(), {ready:"ready", waiting:"loading", local:"failed"});
  assert.match(again.queue.items.find(item => item.name === "local").error, /Add it again/);
  assert.equal(again.records.size, 3);

  // A second tab shows them but leaves the work to the first.
  const other = setup({records:first.records});
  await other.queue.open({resume:false});
  assert.equal(other.states().waiting, "cancelled");
  assert.equal(other.gates.size, 0);
});

test("when saving is refused the Library still works and says so", async () => {
  const {queue, store, settle, states} = setup();
  store.put = store.all = async () => { throw new Error("QuotaExceededError"); };
  await queue.open();
  queue.add([entry("a")]);
  await settle("a");
  assert.deepEqual([states(), queue.saved], [{a:"ready"}, false]);
});

test("a collection is looked up once at a time and reports repeats and leftovers", async () => {
  let looks = 0, answer;
  const where = {site:"pinterest", user:"someone", slug:"some-board"};
  const {queue, settle} = setup({limits:{items:2}, collect:() => { looks += 1; return new Promise((resolve, reject) => { answer = {resolve, reject}; }); }});
  queue.add([entry("a")]);
  await settle("a");
  queue.gather(where);
  queue.gather({...where, slug:"Some-Board"});
  assert.equal(looks, 1);
  assert.equal(queue.progress.looking, 1);
  answer.reject(new Error("No answer."));
  await tick();
  assert.deepEqual([queue.collections[0].state, queue.collections[0].error], ["failed", "No answer."]);
  queue.retry();
  answer.resolve({entries:["a", "b", "c"].map(name => entry(name)), text:"3 of 3 from Board.", partial:false});
  await tick();
  const [note] = queue.collections;
  assert.equal(note.text, "3 of 3 from Board. 1 already in the Library. 1 left out: the Library holds 2.");
  assert.equal(note.partial, true);
  queue.dismiss(note.id);
  assert.deepEqual([queue.collections.length, queue.counts.total], [0, 2]);
});
