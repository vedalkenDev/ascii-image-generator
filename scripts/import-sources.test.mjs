// Run with: node --test scripts/import-sources.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { cropPixels, dragBox } from "../studio/crop.js";
import { fileName, largest, pageLinks, pagePlan, pictureUrls, plan, proxied, publicPage, renditions, webUrl } from "../studio/sources.js";

const PIN = "ab/cd/ef/abcdef0123456789abcdef0123456789.jpg";
const pin = size => `https://i.pinimg.com/${size}/${PIN}`;
const img = attributes => ({getAttribute:name => attributes[name] ?? null});
const steps = input => plan({file:null, pictures:[], links:[], ...input});
const order = list => list.map(step => [step.kind, step.url ?? step.file ?? step.page]);

test("only addresses a fetch can use are kept, exactly as supplied", () => {
  assert.equal(webUrl(" https://a.example/Photo.JPG?x=1 "), "https://a.example/Photo.JPG?x=1");
  assert.equal(webUrl("//a.example/p.jpg"), "https://a.example/p.jpg");
  assert.equal(webUrl("data:image/png;base64,AAAA"), "data:image/png;base64,AAAA");
  for (const bad of ["javascript:alert(1)", "/local/photo.jpg", "data:text/html,x", "file:///etc/hosts", "", null]) assert.equal(webUrl(bad), "");
});

test("the widest srcset entry wins, also when addresses hold commas", () => {
  assert.equal(largest("https://a.example/s.jpg 236w, https://a.example/l.jpg 736w"), "https://a.example/l.jpg");
  assert.equal(largest("https://a.example/w_200,h_100/a.jpg 1x, https://a.example/w_400,h_200/a.jpg 2x"), "https://a.example/w_400,h_200/a.jpg");
  assert.equal(largest(null), "");
});

test("a picture lists its addresses best first", () => {
  assert.deepEqual(pictureUrls(img({"data-pin-media":pin("originals"), srcset:`${pin("236x")} 1x, ${pin("736x")} 2x`, src:pin("236x")})),
    [pin("originals"), pin("736x"), pin("236x")]);
});

test("links skip comments, titles and prose", () => {
  assert.deepEqual(pageLinks("# note\r\nhttps://a.example/1", "https://a.example/1\nA page title", ""), ["https://a.example/1"]);
  assert.deepEqual(pageLinks("", "", "https://a.example/1"), ["https://a.example/1"]);
  assert.deepEqual(pageLinks("", "", "see https://a.example/1 for more"), []);
});

test("known hosts offer better and smaller sizes", () => {
  assert.deepEqual(renditions(pin("236x")), {better:[pin("originals"), pin("1200x"), pin("736x")], smaller:[]});
  assert.deepEqual(renditions(pin("originals")), {better:[], smaller:[pin("1200x"), pin("736x")]});
  const cosmos = "https://cdn.cosmos.so/c17913be-0000";
  assert.deepEqual(renditions(`${cosmos}?format=webp&w=400`).better, [cosmos, `${cosmos}?format=webp&w=2048`]);
  assert.deepEqual(renditions("https://a.example/236x/photo.jpg"), {better:[], smaller:[]});
});

test("only public pin and element pages are looked up, by id alone", () => {
  for (const url of ["https://www.pinterest.com/pin/123/", "https://in.pinterest.com/pin/123/?invite_code=abc", "https://www.pinterest.co.uk/pin/a-title--123/", "https://pinterest.com.au/pin/123"]) {
    assert.deepEqual(publicPage(url), {site:"pinterest", id:"123"}, url);
  }
  for (const url of ["https://www.cosmos.so/e/456", "https://cosmos.so/e/456/canvas?x=1", "https://www.cosmos.so/e/456/similar"]) {
    assert.deepEqual(publicPage(url), {site:"cosmos", id:"456"}, url);
  }
  for (const url of ["https://pin.it/abc", "https://www.pinterest.com/someone/board/", "https://www.cosmos.so/someone/cluster", "https://pinterest.com.evil.example/pin/123", "https://evilpinterest.com/pin/123", "https://notcosmos.so/e/1", "blob:https://www.cosmos.so/e/1"]) {
    assert.equal(publicPage(url), null, url);
  }
});

test("a dropped pin tries a better copy, then the file, then its address, then smaller, then the page", () => {
  const file = {name:"pin.jpg"};
  assert.deepEqual(order(steps({file, pictures:[[pin("736x")]], links:["https://www.pinterest.com/pin/123/"]})), [
    ["upgrade", pin("originals")], ["upgrade", pin("1200x")],
    ["supplied", file], ["supplied", pin("736x")],
    ["page", {site:"pinterest", id:"123"}],
  ]);
});

test("a supplied original is never replaced and a file alone stays one step", () => {
  assert.deepEqual(order(steps({pictures:[[pin("originals"), pin("236x")]]})).slice(0, 2), [["supplied", pin("originals")], ["supplied", pin("236x")]]);
  const file = {name:"photo.png"};
  assert.deepEqual(order(steps({file})), [["supplied", file]]);
});

test("an unknown link is a lookup only when nothing else was supplied", () => {
  assert.deepEqual(order(steps({links:["https://a.example/page", "https://b.example/page"]})), [["lookup", "https://a.example/page"]]);
  assert.deepEqual(order(steps({pictures:[["https://a.example/p.jpg"]], links:["https://a.example/page"]})), [["supplied", "https://a.example/p.jpg"]]);
  assert.deepEqual(steps({}), []);
});

test("a page's picture is named after the page", () => {
  const found = pagePlan({site:"cosmos", id:"456"}, "https://cdn.cosmos.so/c17913be-0000");
  assert.deepEqual(found.map(step => step.kind), ["supplied", "fallback"]);
  assert(found.every(step => step.name === "cosmos-456"));
});

test("private and signed addresses never reach the image proxy", () => {
  assert.equal(proxied("https://a.example/p.jpg#part"), "https://wsrv.nl/?url=https%3A%2F%2Fa.example%2Fp.jpg");
  assert.equal(proxied("https://a.example/p.avif", {convert:true}), "https://wsrv.nl/?url=https%3A%2F%2Fa.example%2Fp.avif&output=png");
  for (const url of [
    "data:image/png;base64,AAAA", "blob:https://a.example/1", "http://localhost/p.jpg", "http://192.168.0.2/p.jpg", "http://[::1]/p.jpg",
    "http://nas/p.jpg", "https://files.corp/p.jpg", "https://a.example:8443/p.jpg", "https://me:pw@a.example/p.jpg",
    "https://a.example/p.jpg?X-Amz-Signature=1", "https://a.example/p.jpg?token=1", "https://a.example/p.jpg?sig=1", "https://a.example/p.jpg?api_key=1",
  ]) assert.equal(proxied(url), "", url);
});

test("names come from the address without its query", () => {
  assert.equal(fileName("https://a.example/my%20photo.jpg?x=1"), "my photo.jpg");
  assert.equal(fileName("https://a.example/"), "web image");
  assert.equal(fileName("https://cdn.cosmos.so/c17913be-0000"), "cosmos image");
  assert.equal(fileName("data:image/png;base64,AAAA"), "dropped image");
});

test("a drag in any direction crops the same source pixels", () => {
  const box = {x:.25, y:.25, width:.5, height:.25};
  assert.deepEqual(dragBox({x:.25, y:.25}, {x:.75, y:.5}), box);
  assert.deepEqual(dragBox({x:.75, y:.5}, {x:.25, y:.25}), box);
  assert.deepEqual(dragBox({x:.5, y:.5}, {x:2, y:-1}), {x:.5, y:0, width:.5, height:.5});
  assert.deepEqual(cropPixels(box, 1600, 800, 2048), {x:400, y:200, width:800, height:200, outWidth:800, outHeight:200});
});

test("a crop stays inside the frame and within the size limit", () => {
  assert.deepEqual(cropPixels({x:0, y:0, width:1, height:1}, 4096, 2048, 2048), {x:0, y:0, width:4096, height:2048, outWidth:2048, outHeight:1024});
  assert.deepEqual(cropPixels({x:1, y:1, width:0, height:0}, 100, 50, 2048), {x:99, y:49, width:1, height:1, outWidth:1, outHeight:1});
});

test("a picker link only imports HTTPS images on the two supported hosts", async () => {
  const {sitePicture} = await import("../studio/sources.js");
  for (const url of [pin("736x"), "https://cdn.cosmos.so/abc?format=webp&w=400"]) {
    assert.equal(sitePicture(url), url);
  }
  for (const bad of ["http://i.pinimg.com/a", "https://i.pinimg.com.example.org/a",
    "https://cdn.cosmos.so:81/a", "https://user@cdn.cosmos.so/a", "not a URL"]) {
    assert.equal(sitePicture(bad), "");
  }
});
