<script module>
const a = $derived.deep(1);
export const b = () => a;
</script>
<script>
import { derived } from './x';
let c = $derived;
</script>
{$derived}{c}