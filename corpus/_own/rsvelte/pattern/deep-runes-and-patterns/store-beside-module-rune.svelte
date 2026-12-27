<script module>
const a = $state(1);
const b = $state.raw(1);
export { a, b };
</script>
<script>
import { state } from './x';
foo($state);
</script>
{$state}