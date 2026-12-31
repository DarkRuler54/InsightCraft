// Run only on the synthetic reports assembled by setup/release.py. No external resources.
const fs=require("node:fs");
const path=require("node:path");
const assert=require("node:assert/strict");
const {JSDOM, VirtualConsole}=require("jsdom");
const dir=path.resolve(__dirname,"../dist");
const errors=[];
const logs=new VirtualConsole();
logs.on("jsdomError",e=>errors.push(e.message));
let count=0;
for(const suffix of ["-Analyse.html","-Beispiel-Vertrieb.html"]){
 const name=fs.readdirSync(dir).find(s=>s.endsWith(suffix));
 const doc=new JSDOM(fs.readFileSync(path.join(dir,name),"utf8"),
    {runScripts:"dangerously",virtualConsole:logs});
 const {document:d,Event}=doc.window;
 const get=q=>d.querySelector(q),all=q=>[...d.querySelectorAll(q)];
 const model=JSON.parse(get("#results").textContent);
 const selectors=all("select"),tabs=all("nav button");
 const input=(el,kind)=>el.dispatchEvent(new Event(kind,{bubbles:true}));
 assert.equal(tabs.length,2);
 assert.equal(selectors.length,suffix==="-Analyse.html"?2:1);
 assert.equal(model.views.length,selectors.length===2?35:5);
 assert.equal(all("[src],script[src],link,iframe").length,0);
 for(const view of model.views){
  selectors.forEach((s,i)=>s.selectedIndex=view.keys[i]);
  input(selectors.at(-1),"change");
  tabs.forEach((button,j)=>{
   button.click();
   assert.equal(button.getAttribute("aria-pressed"),"true");
   assert.equal(all("article").length,view.pages[j].charts.length);
   assert.ok(get("main svg"));
   assert.doesNotMatch(get("main").innerHTML,/NaN|Infinity|undefined/);
   if(j===0){
    const value=view.pages[0].charts[0].rows[0][1];
    assert.equal(get("strong").textContent,new Intl.NumberFormat("de-DE").format(Number(value)));
   }
   count++;
  });
 }
 get("#reset").click();assert.ok(selectors.every(s=>s.selectedIndex===0));
 const mark=get("svg [role=button]");assert.ok(mark);
 mark.dispatchEvent(new doc.window.KeyboardEvent("keydown",{key:"Enter",bubbles:true}));
 assert.ok(selectors.some(s=>s.selectedIndex>0));
 get("#reset").click();
 tabs[0].click();
 get(".heading button").click();
 assert.ok(get("tbody tr"));
 get("thead th button").click();assert.match(get("th button").textContent,/↑/);
 const search=get("#find");search.value="no-such-value-1234";input(search,"input");
 assert.ok(all("article table").length>=5);assert.match(get("tbody").textContent,/Keine Treffer/);
 get("#reset").click();assert.ok(get("strong"));assert.equal(get("#find").value,"");
 assert.deepEqual(errors,[]);
 doc.window.close();
}
console.log("Passed",count,"pages across all selector combinations, keyboard selection, reset, table, sort and search.");

// Exercise sparse, long and ambiguous user data without any external resources.
for(const en of [false,true]){
 const all=en?"All":"Alle",empty=en?"(empty)":"(leer)";
 const colors=[80,160,20];
 const pie={title:"Sales",rows:[["","10"],[all,"9"]],selector:0,kind:"bars",mode:0,visual:"Pie",color:colors,columns:["Area","Sales"]};
 const table={...pie,kind:"grid",visual:"Table",rows:Array.from({length:323},(_,i)=>["Row-"+i,String(i)])};
 const xy={...pie,visual:"Scatter",kind:"grid",xValues:[1000.25,15.2],rows:[["1.000,25","10"],["15,20","25"]]};
 const sparse={...table,rows:[["a",""],["b","0"],["c","-1"],["d","1"]]};
 const axisA={table:"People",field:"Name",values:[null,"",all,empty]};
 const axisB={table:"Sales",field:"Name",values:[null,"A"]};
 const data={name:"<svg onload='throw 1'>",en,dimensions:[axisA,axisB],views:[]};
 axisA.values.forEach((value,i)=>axisB.values.forEach((_,j)=>{
  const charts=i&&j?[{...pie,rows:[]}]:[i?{...pie,rows:[[value,"1"]]}:pie,table,xy,sparse];
  data.views.push({keys:[i,j],pages:[{name:"one",charts}]});
 }));
 const template=fs.readFileSync(path.resolve(__dirname,"../src/web.html"),"utf8");
 const dom=new JSDOM(template.replace("%%REPORT%%",()=>JSON.stringify(data).replaceAll("<","\\u003c")),
      {runScripts:"dangerously",virtualConsole:logs});
 const {document:d,Event}=dom.window,get=q=>d.querySelector(q),nodes=q=>[...d.querySelectorAll(q)];
 const change=el=>el.dispatchEvent(new Event("change",{bubbles:true}));
 const [first,second]=nodes("select");
 assert.equal(get("h1").textContent,data.name);
 assert.equal(get("header svg"),null);
 assert.equal(new Set(nodes(".toolbar label").map(t=>t.firstChild.textContent)).size,2);
 assert.equal(new Set([...first.options].map(t=>t.textContent)).size,4);
 assert.equal(get(".key button").textContent,empty);
 assert.equal(nodes("article:nth-child(3) circle").length,2);
 assert.ok(get("article:nth-child(3) circle").getAttribute("cx")>400);
 const big=()=>get("article:nth-child(2)"),search=get("#find");
 assert.equal(big().querySelectorAll("tbody tr").length,150);
 big().querySelector(".more").click();
 assert.equal(big().querySelectorAll("tbody tr").length,300);
 assert.equal(d.activeElement.textContent,"Row-150150");
 big().querySelector("th:nth-child(2) button").click();
 assert.equal(big().querySelector("tbody tr").textContent,"Row-322322");
 const setTerm=text=>{search.value=text;search.dispatchEvent(new Event("input",{bubbles:true}))};
 setTerm("Row-3");
 assert.equal(big().querySelector("tbody tr").textContent,"Row-322322");
 assert.ok(big().querySelector('th[aria-sort="descending"]'));
 const event=name=>dom.window.dispatchEvent(new Event(name));
 event("beforeprint");
 assert.match(get(".print-only").textContent,/Row-3/);
 assert.equal(big().querySelectorAll("tbody tr").length,table.rows.filter(row=>row[0].includes("Row-3")).length);
 event("afterprint");setTerm("");
 event("beforeprint");
 assert.equal(big().querySelectorAll("tbody tr").length,323);
 assert.equal(big().querySelector(".more").hidden,true);
 event("afterprint");
 assert.equal(big().querySelectorAll("tbody tr").length,150);
 assert.equal(big().querySelector(".more").hidden,false);
 const last=get("article:nth-child(4)");
 last.querySelector("th:nth-child(2) button").click();
 assert.equal(last.querySelector("tbody").lastChild.firstChild.textContent,"a");
 get('svg [role="button"]').dispatchEvent(new dom.window.KeyboardEvent("keydown",{key:" ",bubbles:true}));
 assert.equal(first.selectedIndex,1);assert.equal(d.activeElement,first);
 assert.equal(get('svg [role="button"]').getAttribute("aria-pressed"),"true");
 second.selectedIndex=1;change(second);
 assert.equal(get("article .nothing").textContent,en?"No data":"Keine Daten");
 assert.equal(get("article .heading button"),null);
 get("#reset").click();
 assert.equal(first.selectedIndex+second.selectedIndex,0);
 assert.equal(big().querySelector("tbody tr").textContent,"Row-00");
 assert.deepEqual(errors,[]);
 dom.window.close();
}
console.log("Passed DE/EN edge cases for formatted scatter coordinates, sparse data, keyboard, labels, sorting, long tables and print events.");
