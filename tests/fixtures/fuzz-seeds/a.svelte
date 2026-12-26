<script lang="ts">
  import A from './A.svelte'
  let {a=1}:{a?:number}=$props()
</script>
<svelte:head><title>{a}</title></svelte:head>
{#if a>1}<p class="x {a}" class:on={a}>one {a}</p>{:else if b}two{:else}<A {a} on:click={()=>a++}/>{/if}
{#each xs as {id,name},i (id)}<li>{i}: {name}</li>{:else}none{/each}
{#await p}wait{:then v}{@html v}{:catch e}{e}{/await}
{#snippet s(x)}<b>{x}</b>{/snippet}{@render s(1)}
<style>p{color:red}</style>
