/* should not generate diagnostics */
async function addToCart(data) {
	'use server';
}

async function requestUsername(formData) {
	'use server';
	const username = formData.get('username');
}

async function addToCart2(data) {
	"use server";
}

async function requestUsername2(formData) {
	"use server";
	const username = formData.get('username');
}

function addToCart3(data) {
	console.log("test");
	'use server';
}

function requestUsername3(formData) {
	const username = formData.get('username');
	'use server';
}

function addToCart4(data) {
	console.log("use server");
}

function requestUsername4(formData) {
	console.log("use server");
	const username = formData.get('username');
}

const addToCart5 = async (data) => {
	'use server';
}

const requestUsername5 = async (formData) => {
	'use server';
	const username = formData.get('username');
}

const addToCart6 = async (data) => {
	"use server";
}

const requestUsername6 = async (formData) => {
	"use server";
	const username = formData.get('username');
}

const addToCart7 = (data) => {
	console.log("test");
	'use server';
}

const requestUsername7 = (formData) => {
	const username = formData.get('username');
	'use server';
}

const addToCart8 = (data) => {
	console.log("use server");
}

const requestUsername8 = (formData) => {
	console.log("use server");
	const username = formData.get('username');
}

const addToCart9 = async function (data) {
	'use server';
}

const requestUsername9 = async function (formData) {
	'use server';
	const username = formData.get('username');
}

const addToCart10 = async function (data) {
	"use server";
}

const requestUsername10 = async function (formData) {
	"use server";
	const username = formData.get('username');
}

const addToCart11 = function (data) {
	console.log("test");
	'use server';
}

const requestUsername11 = function (formData) {
	const username = formData.get('username');
	'use server';
}

const addToCart12 = function (data) {
	console.log("use server");
}

const requestUsername12 = function (formData) {
	console.log("use server");
	const username = formData.get('username');
}

async function addToCart13(data) {
	`use server`;
}

function addToCart14(data) {
	`use server`;
}

const addToCart15 = async (data) => {
	`use server`;
}

const addToCart16 = (data) => {
	`use server`;
}

const addToCart17 = async function (data) {
	`use server`;
}

const addToCart18 = function (data) {
	`use server`;
}

const addToCart19 = async function* (data) {
	'use server';
}

const addToCart20 = async function* (data) {
	"use server";
}

const addToCart21 = function* (data) {
	'use server';
}

const addToCart22 = function* (data) {
	"use server";
}

function* addToCart23(data) {
	'use server';
}

async function* addToCart24(data) {
	'use server';
}

export async function addToCart25(data) {
	'use server';
}

export default async function addToCart26(data) {
	'use server';
}

const validObj1 = {
	async action() {
		'use server';
	}
};

const validObj2 = {
	async action() {
		'use server';
		const x = 1;
	}
};

class Foo {
	constructor() {
		'use server';
	}
}

class Foo2 {
	constructor() { }

	async action() {
		'use server';
	}
}

class Foo3 {
	static async action() {
		'use server';
	}
}

function outer() {
	async function inner() {
		'use server';
	}
}

const action = async function named(data) {
	'use server';
}

function addToCart27(data) {
	'use strict';
	console.log('use server');
}

function empty() { }

const fn = () => 'use server';

const Valid1 = () => <form action={async () => { 'use server'; }} />

const Valid2 = () => <button onClick={async () => { 'use server'; doSomething(); }} />

async function action2() {
	'use strict';
	'use server';
}

function action3() {
	'use strict';
	'use server';
}
