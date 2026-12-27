<script>
let a = $state(0);
let b = $state();
let c;
function f(o) {
 ({ a, b = a } = o);
 [a, b] = [b, a];
 ({ x: { a } = {}, y: [b = a] = [] } = o);
 const r = ({ a } = o);
 if (({ a } = o)) {}
 return [a, c] = o;
}
function g(o) { o = 1; ({ a } = o); ({ c } = o); }
function* h(o) { ({ [yield]: a, c, b = a } = o); ({ a, b: [b], ...c } = o); [o.x, a] = o; const k = () => { ({ a } = o); }; }
async function i(o) { ({ a = await 1 } = o); ({ x: { a } = await 2 } = o); }
</script>
{a}{b}