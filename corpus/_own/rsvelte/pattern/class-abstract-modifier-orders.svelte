<script lang="ts">
	abstract class Shape {
		abstract protected area(): number;
		abstract public name(): string;
		abstract protected get sides(): number;
		abstract private reset(): void;
		abstract async load(): Promise<void>;
	}
</script>
