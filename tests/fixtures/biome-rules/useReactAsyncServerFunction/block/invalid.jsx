/* should generate diagnostics */
function addToCart(data) {
	'use server';
}

function requestUsername(formData) {
	'use server';
	const username = formData.get('username');
}

function addToCart2(data) {
	"use server";
}

function requestUsername2(formData) {
	"use server";
	const username = formData.get('username');
}

const addToCart3 = (data) => {
	'use server';
}

const requestUsername3 = (formData) => {
	'use server';
	const username = formData.get('username');
}

const addToCart4 = (data) => {
	"use server";
}

const requestUsername4 = (formData) => {
	"use server";
	const username = formData.get('username');
}

const addToCart5 = function (data) {
	'use server';
}

const requestUsername5 = function (formData) {
	'use server';
	const username = formData.get('username');
}

const addToCart6 = function (data) {
	"use server";
}

const requestUsername6 = function (formData) {
	"use server";
	const username = formData.get('username');
}

export function addToCart7(data) {
	'use server';
}

export default function addToCart8(data) {
	'use server';
}

const obj = {
	action() {
		'use server';
	}
};

class Foo {
	constructor() { }

	action() {
		'use server';
	}
}

class Foo2 {
	static action() {
		'use server';
	}
}

function outer() {
	function inner() {
		'use server';
	}
}

const action = function named(data) {
	'use server';
}

const Invalid1 = () => <form action={() => { 'use server'; }} />

const Invalid2 = () => <form
	action={function () {
		'use server';
		doSomething();
	}}
/>
