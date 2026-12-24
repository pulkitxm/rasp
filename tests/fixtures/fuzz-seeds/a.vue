<script setup lang="ts">
import {ref} from 'vue'
const a=ref<number>(1)
</script>
<template><div :class="{a:b,'c-d':e}" @click="go($event);a++" v-for="(x,i) in xs" :key="i"><p v-if="a>1">{{a+1|f}} text</p><p v-else>{{ 'b' }}</p>
<slot name="s" v-bind="p"/><my-c v-model.trim="m" #default="{item}">{{item.a}}</my-c></div></template>
<style scoped lang="scss">.a{.b{c:d}}</style>
