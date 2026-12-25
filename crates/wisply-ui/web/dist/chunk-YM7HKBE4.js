import{d as ri}from"./chunk-ICZPU6UV.js";import{a as ei,b as it,e as Ca,g as ti,i as $,k as En,m as Ee,n as ni,o as Pa,p as ai,r as An,s as te}from"./chunk-FIRXRYIN.js";var _t=ei((Lv,Fa)=>{"use strict";var xt=typeof Reflect=="object"?Reflect:null,ii=xt&&typeof xt.apply=="function"?xt.apply:function(a,t,e){return Function.prototype.apply.call(a,t,e)},wn;xt&&typeof xt.ownKeys=="function"?wn=xt.ownKeys:Object.getOwnPropertySymbols?wn=function(a){return Object.getOwnPropertyNames(a).concat(Object.getOwnPropertySymbols(a))}:wn=function(a){return Object.getOwnPropertyNames(a)};function nu(n){console&&console.warn&&console.warn(n)}var si=Number.isNaN||function(a){return a!==a};function oe(){oe.init.call(this)}Fa.exports=oe;Fa.exports.once=ou;oe.EventEmitter=oe;oe.prototype._events=void 0;oe.prototype._eventsCount=0;oe.prototype._maxListeners=void 0;var oi=10;function Rn(n){if(typeof n!="function")throw new TypeError('The "listener" argument must be of type Function. Received type '+typeof n)}Object.defineProperty(oe,"defaultMaxListeners",{enumerable:!0,get:function(){return oi},set:function(n){if(typeof n!="number"||n<0||si(n))throw new RangeError('The value of "defaultMaxListeners" is out of range. It must be a non-negative number. Received '+n+".");oi=n}});oe.init=function(){(this._events===void 0||this._events===Object.getPrototypeOf(this)._events)&&(this._events=Object.create(null),this._eventsCount=0),this._maxListeners=this._maxListeners||void 0};oe.prototype.setMaxListeners=function(a){if(typeof a!="number"||a<0||si(a))throw new RangeError('The value of "n" is out of range. It must be a non-negative number. Received '+a+".");return this._maxListeners=a,this};function li(n){return n._maxListeners===void 0?oe.defaultMaxListeners:n._maxListeners}oe.prototype.getMaxListeners=function(){return li(this)};oe.prototype.emit=function(a){for(var t=[],e=1;e<arguments.length;e++)t.push(arguments[e]);var r=a==="error",i=this._events;if(i!==void 0)r=r&&i.error===void 0;else if(!r)return!1;if(r){var o;if(t.length>0&&(o=t[0]),o instanceof Error)throw o;var s=new Error("Unhandled error."+(o?" ("+o.message+")":""));throw s.context=o,s}var l=i[a];if(l===void 0)return!1;if(typeof l=="function")ii(l,this,t);else for(var u=l.length,d=fi(l,u),e=0;e<u;++e)ii(d[e],this,t);return!0};function ui(n,a,t,e){var r,i,o;if(Rn(t),i=n._events,i===void 0?(i=n._events=Object.create(null),n._eventsCount=0):(i.newListener!==void 0&&(n.emit("newListener",a,t.listener?t.listener:t),i=n._events),o=i[a]),o===void 0)o=i[a]=t,++n._eventsCount;else if(typeof o=="function"?o=i[a]=e?[t,o]:[o,t]:e?o.unshift(t):o.push(t),r=li(n),r>0&&o.length>r&&!o.warned){o.warned=!0;var s=new Error("Possible EventEmitter memory leak detected. "+o.length+" "+String(a)+" listeners added. Use emitter.setMaxListeners() to increase limit");s.name="MaxListenersExceededWarning",s.emitter=n,s.type=a,s.count=o.length,nu(s)}return n}oe.prototype.addListener=function(a,t){return ui(this,a,t,!1)};oe.prototype.on=oe.prototype.addListener;oe.prototype.prependListener=function(a,t){return ui(this,a,t,!0)};function au(){if(!this.fired)return this.target.removeListener(this.type,this.wrapFn),this.fired=!0,arguments.length===0?this.listener.call(this.target):this.listener.apply(this.target,arguments)}function di(n,a,t){var e={fired:!1,wrapFn:void 0,target:n,type:a,listener:t},r=au.bind(e);return r.listener=t,e.wrapFn=r,r}oe.prototype.once=function(a,t){return Rn(t),this.on(a,di(this,a,t)),this};oe.prototype.prependOnceListener=function(a,t){return Rn(t),this.prependListener(a,di(this,a,t)),this};oe.prototype.removeListener=function(a,t){var e,r,i,o,s;if(Rn(t),r=this._events,r===void 0)return this;if(e=r[a],e===void 0)return this;if(e===t||e.listener===t)--this._eventsCount===0?this._events=Object.create(null):(delete r[a],r.removeListener&&this.emit("removeListener",a,e.listener||t));else if(typeof e!="function"){for(i=-1,o=e.length-1;o>=0;o--)if(e[o]===t||e[o].listener===t){s=e[o].listener,i=o;break}if(i<0)return this;i===0?e.shift():ru(e,i),e.length===1&&(r[a]=e[0]),r.removeListener!==void 0&&this.emit("removeListener",a,s||t)}return this};oe.prototype.off=oe.prototype.removeListener;oe.prototype.removeAllListeners=function(a){var t,e,r;if(e=this._events,e===void 0)return this;if(e.removeListener===void 0)return arguments.length===0?(this._events=Object.create(null),this._eventsCount=0):e[a]!==void 0&&(--this._eventsCount===0?this._events=Object.create(null):delete e[a]),this;if(arguments.length===0){var i=Object.keys(e),o;for(r=0;r<i.length;++r)o=i[r],o!=="removeListener"&&this.removeAllListeners(o);return this.removeAllListeners("removeListener"),this._events=Object.create(null),this._eventsCount=0,this}if(t=e[a],typeof t=="function")this.removeListener(a,t);else if(t!==void 0)for(r=t.length-1;r>=0;r--)this.removeListener(a,t[r]);return this};function ci(n,a,t){var e=n._events;if(e===void 0)return[];var r=e[a];return r===void 0?[]:typeof r=="function"?t?[r.listener||r]:[r]:t?iu(r):fi(r,r.length)}oe.prototype.listeners=function(a){return ci(this,a,!0)};oe.prototype.rawListeners=function(a){return ci(this,a,!1)};oe.listenerCount=function(n,a){return typeof n.listenerCount=="function"?n.listenerCount(a):hi.call(n,a)};oe.prototype.listenerCount=hi;function hi(n){var a=this._events;if(a!==void 0){var t=a[n];if(typeof t=="function")return 1;if(t!==void 0)return t.length}return 0}oe.prototype.eventNames=function(){return this._eventsCount>0?wn(this._events):[]};function fi(n,a){for(var t=new Array(a),e=0;e<a;++e)t[e]=n[e];return t}function ru(n,a){for(;a+1<n.length;a++)n[a]=n[a+1];n.pop()}function iu(n){for(var a=new Array(n.length),t=0;t<a.length;++t)a[t]=n[t].listener||n[t];return a}function ou(n,a){return new Promise(function(t,e){function r(o){n.removeListener(a,i),e(o)}function i(){typeof n.removeListener=="function"&&n.removeListener("error",r),t([].slice.call(arguments))}gi(n,a,i,{once:!0}),a!=="error"&&su(n,r,{once:!0})})}function su(n,a,t){typeof n.on=="function"&&gi(n,"error",a,t)}function gi(n,a,t,e){if(typeof n.on=="function")e.once?n.once(a,t):n.on(a,t);else if(typeof n.addEventListener=="function")n.addEventListener(a,function r(i){e.once&&n.removeEventListener(a,r),t(i)});else throw new TypeError('The "emitter" argument must be of type EventEmitter. Received type '+typeof n)}});var ur=ei((em,go)=>{go.exports=function(a){return a!==null&&typeof a=="object"&&typeof a.addUndirectedEdgeWithKey=="function"&&typeof a.dropNode=="function"&&typeof a.multi=="boolean"}});var bi=it(_t(),1);function lu(){let n=arguments[0];for(let a=1,t=arguments.length;a<t;a++)if(arguments[a])for(let e in arguments[a])n[e]=arguments[a][e];return n}var ge=lu;typeof Object.assign=="function"&&(ge=Object.assign);function we(n,a,t,e){let r=n._nodes.get(a),i=null;return r&&(e==="mixed"?i=r.out&&r.out[t]||r.undirected&&r.undirected[t]:e==="directed"?i=r.out&&r.out[t]:i=r.undirected&&r.undirected[t]),i}function ve(n){return typeof n=="object"&&n!==null}function yi(n){let a;for(a in n)return!1;return!0}function Ae(n,a,t){Object.defineProperty(n,a,{enumerable:!1,configurable:!1,writable:!0,value:t})}function Ce(n,a,t){let e={enumerable:!0,configurable:!0};typeof t=="function"?e.get=t:(e.value=t,e.writable=!1),Object.defineProperty(n,a,e)}function pi(n){return!(!ve(n)||n.attributes&&!Array.isArray(n.attributes))}function uu(){let n=Math.floor(Math.random()*256)&255;return()=>n++}function Be(){let n=arguments,a=null,t=-1;return{[Symbol.iterator](){return this},next(){let e=null;do{if(a===null){if(t++,t>=n.length)return{done:!0};a=n[t][Symbol.iterator]()}if(e=a.next(),e.done){a=null;continue}break}while(!0);return e}}}function St(){return{[Symbol.iterator](){return this},next(){return{done:!0}}}}var Jt=class extends Error{constructor(a){super(),this.name="GraphError",this.message=a}},H=class n extends Jt{constructor(a){super(a),this.name="InvalidArgumentsGraphError",typeof Error.captureStackTrace=="function"&&Error.captureStackTrace(this,n.prototype.constructor)}},O=class n extends Jt{constructor(a){super(a),this.name="NotFoundGraphError",typeof Error.captureStackTrace=="function"&&Error.captureStackTrace(this,n.prototype.constructor)}},X=class n extends Jt{constructor(a){super(a),this.name="UsageGraphError",typeof Error.captureStackTrace=="function"&&Error.captureStackTrace(this,n.prototype.constructor)}};function xi(n,a){this.key=n,this.attributes=a,this.clear()}xi.prototype.clear=function(){this.inDegree=0,this.outDegree=0,this.undirectedDegree=0,this.undirectedLoops=0,this.directedLoops=0,this.in={},this.out={},this.undirected={}};function _i(n,a){this.key=n,this.attributes=a,this.clear()}_i.prototype.clear=function(){this.inDegree=0,this.outDegree=0,this.directedLoops=0,this.in={},this.out={}};function Ti(n,a){this.key=n,this.attributes=a,this.clear()}Ti.prototype.clear=function(){this.undirectedDegree=0,this.undirectedLoops=0,this.undirected={}};function Et(n,a,t,e,r){this.key=a,this.attributes=r,this.undirected=n,this.source=t,this.target=e}Et.prototype.attach=function(){let n="out",a="in";this.undirected&&(n=a="undirected");let t=this.source.key,e=this.target.key;this.source[n][e]=this,!(this.undirected&&t===e)&&(this.target[a][t]=this)};Et.prototype.attachMulti=function(){let n="out",a="in",t=this.source.key,e=this.target.key;this.undirected&&(n=a="undirected");let r=this.source[n],i=r[e];if(typeof i>"u"){r[e]=this,this.undirected&&t===e||(this.target[a][t]=this);return}i.previous=this,this.next=i,r[e]=this,this.target[a][t]=this};Et.prototype.detach=function(){let n=this.source.key,a=this.target.key,t="out",e="in";this.undirected&&(t=e="undirected"),delete this.source[t][a],delete this.target[e][n]};Et.prototype.detachMulti=function(){let n=this.source.key,a=this.target.key,t="out",e="in";this.undirected&&(t=e="undirected"),this.previous===void 0?this.next===void 0?(delete this.source[t][a],delete this.target[e][n]):(this.next.previous=void 0,this.source[t][a]=this.next,this.target[e][n]=this.next):(this.previous.next=this.next,this.next!==void 0&&(this.next.previous=this.previous))};var Si=0,Ei=1,du=2,Ai=3;function Ue(n,a,t,e,r,i,o){let s,l,u,d;if(e=""+e,t===Si){if(s=n._nodes.get(e),!s)throw new O(`Graph.${a}: could not find the "${e}" node in the graph.`);u=r,d=i}else if(t===Ai){if(r=""+r,l=n._edges.get(r),!l)throw new O(`Graph.${a}: could not find the "${r}" edge in the graph.`);let c=l.source.key,h=l.target.key;if(e===c)s=l.target;else if(e===h)s=l.source;else throw new O(`Graph.${a}: the "${e}" node is not attached to the "${r}" edge (${c}, ${h}).`);u=i,d=o}else{if(l=n._edges.get(e),!l)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`);t===Ei?s=l.source:s=l.target,u=r,d=i}return[s,u,d]}function cu(n,a,t){n.prototype[a]=function(e,r,i){let[o,s]=Ue(this,a,t,e,r,i);return o.attributes[s]}}function hu(n,a,t){n.prototype[a]=function(e,r){let[i]=Ue(this,a,t,e,r);return i.attributes}}function fu(n,a,t){n.prototype[a]=function(e,r,i){let[o,s]=Ue(this,a,t,e,r,i);return o.attributes.hasOwnProperty(s)}}function gu(n,a,t){n.prototype[a]=function(e,r,i,o){let[s,l,u]=Ue(this,a,t,e,r,i,o);return s.attributes[l]=u,this.emit("nodeAttributesUpdated",{key:s.key,type:"set",attributes:s.attributes,name:l}),this}}function pu(n,a,t){n.prototype[a]=function(e,r,i,o){let[s,l,u]=Ue(this,a,t,e,r,i,o);if(typeof u!="function")throw new H(`Graph.${a}: updater should be a function.`);let d=s.attributes,c=u(d[l]);return d[l]=c,this.emit("nodeAttributesUpdated",{key:s.key,type:"set",attributes:s.attributes,name:l}),this}}function vu(n,a,t){n.prototype[a]=function(e,r,i){let[o,s]=Ue(this,a,t,e,r,i);return delete o.attributes[s],this.emit("nodeAttributesUpdated",{key:o.key,type:"remove",attributes:o.attributes,name:s}),this}}function mu(n,a,t){n.prototype[a]=function(e,r,i){let[o,s]=Ue(this,a,t,e,r,i);if(!ve(s))throw new H(`Graph.${a}: provided attributes are not a plain object.`);return o.attributes=s,this.emit("nodeAttributesUpdated",{key:o.key,type:"replace",attributes:o.attributes}),this}}function bu(n,a,t){n.prototype[a]=function(e,r,i){let[o,s]=Ue(this,a,t,e,r,i);if(!ve(s))throw new H(`Graph.${a}: provided attributes are not a plain object.`);return ge(o.attributes,s),this.emit("nodeAttributesUpdated",{key:o.key,type:"merge",attributes:o.attributes,data:s}),this}}function yu(n,a,t){n.prototype[a]=function(e,r,i){let[o,s]=Ue(this,a,t,e,r,i);if(typeof s!="function")throw new H(`Graph.${a}: provided updater is not a function.`);return o.attributes=s(o.attributes),this.emit("nodeAttributesUpdated",{key:o.key,type:"update",attributes:o.attributes}),this}}var xu=[{name:n=>`get${n}Attribute`,attacher:cu},{name:n=>`get${n}Attributes`,attacher:hu},{name:n=>`has${n}Attribute`,attacher:fu},{name:n=>`set${n}Attribute`,attacher:gu},{name:n=>`update${n}Attribute`,attacher:pu},{name:n=>`remove${n}Attribute`,attacher:vu},{name:n=>`replace${n}Attributes`,attacher:mu},{name:n=>`merge${n}Attributes`,attacher:bu},{name:n=>`update${n}Attributes`,attacher:yu}];function _u(n){xu.forEach(function({name:a,attacher:t}){t(n,a("Node"),Si),t(n,a("Source"),Ei),t(n,a("Target"),du),t(n,a("Opposite"),Ai)})}function Tu(n,a,t){n.prototype[a]=function(e,r){let i;if(this.type!=="mixed"&&t!=="mixed"&&t!==this.type)throw new X(`Graph.${a}: cannot find this type of edges in your ${this.type} graph.`);if(arguments.length>2){if(this.multi)throw new X(`Graph.${a}: cannot use a {source,target} combo when asking about an edge's attributes in a MultiGraph since we cannot infer the one you want information about.`);let o=""+e,s=""+r;if(r=arguments[2],i=we(this,o,s,t),!i)throw new O(`Graph.${a}: could not find an edge for the given path ("${o}" - "${s}").`)}else{if(t!=="mixed")throw new X(`Graph.${a}: calling this method with only a key (vs. a source and target) does not make sense since an edge with this key could have the other type.`);if(e=""+e,i=this._edges.get(e),!i)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`)}return i.attributes[r]}}function Su(n,a,t){n.prototype[a]=function(e){let r;if(this.type!=="mixed"&&t!=="mixed"&&t!==this.type)throw new X(`Graph.${a}: cannot find this type of edges in your ${this.type} graph.`);if(arguments.length>1){if(this.multi)throw new X(`Graph.${a}: cannot use a {source,target} combo when asking about an edge's attributes in a MultiGraph since we cannot infer the one you want information about.`);let i=""+e,o=""+arguments[1];if(r=we(this,i,o,t),!r)throw new O(`Graph.${a}: could not find an edge for the given path ("${i}" - "${o}").`)}else{if(t!=="mixed")throw new X(`Graph.${a}: calling this method with only a key (vs. a source and target) does not make sense since an edge with this key could have the other type.`);if(e=""+e,r=this._edges.get(e),!r)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`)}return r.attributes}}function Eu(n,a,t){n.prototype[a]=function(e,r){let i;if(this.type!=="mixed"&&t!=="mixed"&&t!==this.type)throw new X(`Graph.${a}: cannot find this type of edges in your ${this.type} graph.`);if(arguments.length>2){if(this.multi)throw new X(`Graph.${a}: cannot use a {source,target} combo when asking about an edge's attributes in a MultiGraph since we cannot infer the one you want information about.`);let o=""+e,s=""+r;if(r=arguments[2],i=we(this,o,s,t),!i)throw new O(`Graph.${a}: could not find an edge for the given path ("${o}" - "${s}").`)}else{if(t!=="mixed")throw new X(`Graph.${a}: calling this method with only a key (vs. a source and target) does not make sense since an edge with this key could have the other type.`);if(e=""+e,i=this._edges.get(e),!i)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`)}return i.attributes.hasOwnProperty(r)}}function Au(n,a,t){n.prototype[a]=function(e,r,i){let o;if(this.type!=="mixed"&&t!=="mixed"&&t!==this.type)throw new X(`Graph.${a}: cannot find this type of edges in your ${this.type} graph.`);if(arguments.length>3){if(this.multi)throw new X(`Graph.${a}: cannot use a {source,target} combo when asking about an edge's attributes in a MultiGraph since we cannot infer the one you want information about.`);let s=""+e,l=""+r;if(r=arguments[2],i=arguments[3],o=we(this,s,l,t),!o)throw new O(`Graph.${a}: could not find an edge for the given path ("${s}" - "${l}").`)}else{if(t!=="mixed")throw new X(`Graph.${a}: calling this method with only a key (vs. a source and target) does not make sense since an edge with this key could have the other type.`);if(e=""+e,o=this._edges.get(e),!o)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`)}return o.attributes[r]=i,this.emit("edgeAttributesUpdated",{key:o.key,type:"set",attributes:o.attributes,name:r}),this}}function wu(n,a,t){n.prototype[a]=function(e,r,i){let o;if(this.type!=="mixed"&&t!=="mixed"&&t!==this.type)throw new X(`Graph.${a}: cannot find this type of edges in your ${this.type} graph.`);if(arguments.length>3){if(this.multi)throw new X(`Graph.${a}: cannot use a {source,target} combo when asking about an edge's attributes in a MultiGraph since we cannot infer the one you want information about.`);let s=""+e,l=""+r;if(r=arguments[2],i=arguments[3],o=we(this,s,l,t),!o)throw new O(`Graph.${a}: could not find an edge for the given path ("${s}" - "${l}").`)}else{if(t!=="mixed")throw new X(`Graph.${a}: calling this method with only a key (vs. a source and target) does not make sense since an edge with this key could have the other type.`);if(e=""+e,o=this._edges.get(e),!o)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`)}if(typeof i!="function")throw new H(`Graph.${a}: updater should be a function.`);return o.attributes[r]=i(o.attributes[r]),this.emit("edgeAttributesUpdated",{key:o.key,type:"set",attributes:o.attributes,name:r}),this}}function Ru(n,a,t){n.prototype[a]=function(e,r){let i;if(this.type!=="mixed"&&t!=="mixed"&&t!==this.type)throw new X(`Graph.${a}: cannot find this type of edges in your ${this.type} graph.`);if(arguments.length>2){if(this.multi)throw new X(`Graph.${a}: cannot use a {source,target} combo when asking about an edge's attributes in a MultiGraph since we cannot infer the one you want information about.`);let o=""+e,s=""+r;if(r=arguments[2],i=we(this,o,s,t),!i)throw new O(`Graph.${a}: could not find an edge for the given path ("${o}" - "${s}").`)}else{if(t!=="mixed")throw new X(`Graph.${a}: calling this method with only a key (vs. a source and target) does not make sense since an edge with this key could have the other type.`);if(e=""+e,i=this._edges.get(e),!i)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`)}return delete i.attributes[r],this.emit("edgeAttributesUpdated",{key:i.key,type:"remove",attributes:i.attributes,name:r}),this}}function Du(n,a,t){n.prototype[a]=function(e,r){let i;if(this.type!=="mixed"&&t!=="mixed"&&t!==this.type)throw new X(`Graph.${a}: cannot find this type of edges in your ${this.type} graph.`);if(arguments.length>2){if(this.multi)throw new X(`Graph.${a}: cannot use a {source,target} combo when asking about an edge's attributes in a MultiGraph since we cannot infer the one you want information about.`);let o=""+e,s=""+r;if(r=arguments[2],i=we(this,o,s,t),!i)throw new O(`Graph.${a}: could not find an edge for the given path ("${o}" - "${s}").`)}else{if(t!=="mixed")throw new X(`Graph.${a}: calling this method with only a key (vs. a source and target) does not make sense since an edge with this key could have the other type.`);if(e=""+e,i=this._edges.get(e),!i)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`)}if(!ve(r))throw new H(`Graph.${a}: provided attributes are not a plain object.`);return i.attributes=r,this.emit("edgeAttributesUpdated",{key:i.key,type:"replace",attributes:i.attributes}),this}}function Lu(n,a,t){n.prototype[a]=function(e,r){let i;if(this.type!=="mixed"&&t!=="mixed"&&t!==this.type)throw new X(`Graph.${a}: cannot find this type of edges in your ${this.type} graph.`);if(arguments.length>2){if(this.multi)throw new X(`Graph.${a}: cannot use a {source,target} combo when asking about an edge's attributes in a MultiGraph since we cannot infer the one you want information about.`);let o=""+e,s=""+r;if(r=arguments[2],i=we(this,o,s,t),!i)throw new O(`Graph.${a}: could not find an edge for the given path ("${o}" - "${s}").`)}else{if(t!=="mixed")throw new X(`Graph.${a}: calling this method with only a key (vs. a source and target) does not make sense since an edge with this key could have the other type.`);if(e=""+e,i=this._edges.get(e),!i)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`)}if(!ve(r))throw new H(`Graph.${a}: provided attributes are not a plain object.`);return ge(i.attributes,r),this.emit("edgeAttributesUpdated",{key:i.key,type:"merge",attributes:i.attributes,data:r}),this}}function ku(n,a,t){n.prototype[a]=function(e,r){let i;if(this.type!=="mixed"&&t!=="mixed"&&t!==this.type)throw new X(`Graph.${a}: cannot find this type of edges in your ${this.type} graph.`);if(arguments.length>2){if(this.multi)throw new X(`Graph.${a}: cannot use a {source,target} combo when asking about an edge's attributes in a MultiGraph since we cannot infer the one you want information about.`);let o=""+e,s=""+r;if(r=arguments[2],i=we(this,o,s,t),!i)throw new O(`Graph.${a}: could not find an edge for the given path ("${o}" - "${s}").`)}else{if(t!=="mixed")throw new X(`Graph.${a}: calling this method with only a key (vs. a source and target) does not make sense since an edge with this key could have the other type.`);if(e=""+e,i=this._edges.get(e),!i)throw new O(`Graph.${a}: could not find the "${e}" edge in the graph.`)}if(typeof r!="function")throw new H(`Graph.${a}: provided updater is not a function.`);return i.attributes=r(i.attributes),this.emit("edgeAttributesUpdated",{key:i.key,type:"update",attributes:i.attributes}),this}}var Cu=[{name:n=>`get${n}Attribute`,attacher:Tu},{name:n=>`get${n}Attributes`,attacher:Su},{name:n=>`has${n}Attribute`,attacher:Eu},{name:n=>`set${n}Attribute`,attacher:Au},{name:n=>`update${n}Attribute`,attacher:wu},{name:n=>`remove${n}Attribute`,attacher:Ru},{name:n=>`replace${n}Attributes`,attacher:Du},{name:n=>`merge${n}Attributes`,attacher:Lu},{name:n=>`update${n}Attributes`,attacher:ku}];function Pu(n){Cu.forEach(function({name:a,attacher:t}){t(n,a("Edge"),"mixed"),t(n,a("DirectedEdge"),"directed"),t(n,a("UndirectedEdge"),"undirected")})}var Fu=[{name:"edges",type:"mixed"},{name:"inEdges",type:"directed",direction:"in"},{name:"outEdges",type:"directed",direction:"out"},{name:"inboundEdges",type:"mixed",direction:"in"},{name:"outboundEdges",type:"mixed",direction:"out"},{name:"directedEdges",type:"directed"},{name:"undirectedEdges",type:"undirected"}];function Iu(n,a,t,e){let r=!1;for(let i in a){if(i===e)continue;let o=a[i];if(r=t(o.key,o.attributes,o.source.key,o.target.key,o.source.attributes,o.target.attributes,o.undirected),n&&r)return o.key}}function Nu(n,a,t,e){let r,i,o,s=!1;for(let l in a)if(l!==e){r=a[l];do{if(i=r.source,o=r.target,s=t(r.key,r.attributes,i.key,o.key,i.attributes,o.attributes,r.undirected),n&&s)return r.key;r=r.next}while(r!==void 0)}}function Ia(n,a){let t=Object.keys(n),e=t.length,r,i=0;return{[Symbol.iterator](){return this},next(){do if(r)r=r.next;else{if(i>=e)return{done:!0};let o=t[i++];if(o===a){r=void 0;continue}r=n[o]}while(!r);return{done:!1,value:{edge:r.key,attributes:r.attributes,source:r.source.key,target:r.target.key,sourceAttributes:r.source.attributes,targetAttributes:r.target.attributes,undirected:r.undirected}}}}}function Mu(n,a,t,e){let r=a[t];if(!r)return;let i=r.source,o=r.target;if(e(r.key,r.attributes,i.key,o.key,i.attributes,o.attributes,r.undirected)&&n)return r.key}function Gu(n,a,t,e){let r=a[t];if(!r)return;let i=!1;do{if(i=e(r.key,r.attributes,r.source.key,r.target.key,r.source.attributes,r.target.attributes,r.undirected),n&&i)return r.key;r=r.next}while(r!==void 0)}function Na(n,a){let t=n[a];if(t.next!==void 0)return{[Symbol.iterator](){return this},next(){if(!t)return{done:!0};let r={edge:t.key,attributes:t.attributes,source:t.source.key,target:t.target.key,sourceAttributes:t.source.attributes,targetAttributes:t.target.attributes,undirected:t.undirected};return t=t.next,{done:!1,value:r}}};let e=!1;return{[Symbol.iterator](){return this},next(){return e===!0?{done:!0}:(e=!0,{done:!1,value:{edge:t.key,attributes:t.attributes,source:t.source.key,target:t.target.key,sourceAttributes:t.source.attributes,targetAttributes:t.target.attributes,undirected:t.undirected}})}}}function zu(n,a){if(n.size===0)return[];if(a==="mixed"||a===n.type)return Array.from(n._edges.keys());let t=a==="undirected"?n.undirectedSize:n.directedSize,e=new Array(t),r=a==="undirected",i=n._edges.values(),o=0,s,l;for(;s=i.next(),s.done!==!0;)l=s.value,l.undirected===r&&(e[o++]=l.key);return e}function wi(n,a,t,e){if(a.size===0)return;let r=t!=="mixed"&&t!==a.type,i=t==="undirected",o,s,l=!1,u=a._edges.values();for(;o=u.next(),o.done!==!0;){if(s=o.value,r&&s.undirected!==i)continue;let{key:d,attributes:c,source:h,target:f}=s;if(l=e(d,c,h.key,f.key,h.attributes,f.attributes,s.undirected),n&&l)return d}}function Bu(n,a){if(n.size===0)return St();let t=a!=="mixed"&&a!==n.type,e=a==="undirected",r=n._edges.values();return{[Symbol.iterator](){return this},next(){let i,o;for(;;){if(i=r.next(),i.done)return i;if(o=i.value,!(t&&o.undirected!==e))break}return{value:{edge:o.key,attributes:o.attributes,source:o.source.key,target:o.target.key,sourceAttributes:o.source.attributes,targetAttributes:o.target.attributes,undirected:o.undirected},done:!1}}}}function Ma(n,a,t,e,r,i){let o=a?Nu:Iu,s;if(t!=="undirected"&&(e!=="out"&&(s=o(n,r.in,i),n&&s)||e!=="in"&&(s=o(n,r.out,i,e?void 0:r.key),n&&s))||t!=="directed"&&(s=o(n,r.undirected,i),n&&s))return s}function Uu(n,a,t,e){let r=[];return Ma(!1,n,a,t,e,function(i){r.push(i)}),r}function Ou(n,a,t){let e=St();return n!=="undirected"&&(a!=="out"&&typeof t.in<"u"&&(e=Be(e,Ia(t.in))),a!=="in"&&typeof t.out<"u"&&(e=Be(e,Ia(t.out,a?void 0:t.key)))),n!=="directed"&&typeof t.undirected<"u"&&(e=Be(e,Ia(t.undirected))),e}function Ga(n,a,t,e,r,i,o){let s=t?Gu:Mu,l;if(a!=="undirected"&&(typeof r.in<"u"&&e!=="out"&&(l=s(n,r.in,i,o),n&&l)||typeof r.out<"u"&&e!=="in"&&(e||r.key!==i)&&(l=s(n,r.out,i,o),n&&l))||a!=="directed"&&typeof r.undirected<"u"&&(l=s(n,r.undirected,i,o),n&&l))return l}function Wu(n,a,t,e,r){let i=[];return Ga(!1,n,a,t,e,r,function(o){i.push(o)}),i}function Hu(n,a,t,e){let r=St();return n!=="undirected"&&(typeof t.in<"u"&&a!=="out"&&e in t.in&&(r=Be(r,Na(t.in,e))),typeof t.out<"u"&&a!=="in"&&e in t.out&&(a||t.key!==e)&&(r=Be(r,Na(t.out,e)))),n!=="directed"&&typeof t.undirected<"u"&&e in t.undirected&&(r=Be(r,Na(t.undirected,e))),r}function $u(n,a){let{name:t,type:e,direction:r}=a;n.prototype[t]=function(i,o){if(e!=="mixed"&&this.type!=="mixed"&&e!==this.type)return[];if(!arguments.length)return zu(this,e);if(arguments.length===1){i=""+i;let s=this._nodes.get(i);if(typeof s>"u")throw new O(`Graph.${t}: could not find the "${i}" node in the graph.`);return Uu(this.multi,e==="mixed"?this.type:e,r,s)}if(arguments.length===2){i=""+i,o=""+o;let s=this._nodes.get(i);if(!s)throw new O(`Graph.${t}:  could not find the "${i}" source node in the graph.`);if(!this._nodes.has(o))throw new O(`Graph.${t}:  could not find the "${o}" target node in the graph.`);return Wu(e,this.multi,r,s,o)}throw new H(`Graph.${t}: too many arguments (expecting 0, 1 or 2 and got ${arguments.length}).`)}}function Vu(n,a){let{name:t,type:e,direction:r}=a,i="forEach"+t[0].toUpperCase()+t.slice(1,-1);n.prototype[i]=function(u,d,c){if(!(e!=="mixed"&&this.type!=="mixed"&&e!==this.type)){if(arguments.length===1)return c=u,wi(!1,this,e,c);if(arguments.length===2){u=""+u,c=d;let h=this._nodes.get(u);if(typeof h>"u")throw new O(`Graph.${i}: could not find the "${u}" node in the graph.`);return Ma(!1,this.multi,e==="mixed"?this.type:e,r,h,c)}if(arguments.length===3){u=""+u,d=""+d;let h=this._nodes.get(u);if(!h)throw new O(`Graph.${i}:  could not find the "${u}" source node in the graph.`);if(!this._nodes.has(d))throw new O(`Graph.${i}:  could not find the "${d}" target node in the graph.`);return Ga(!1,e,this.multi,r,h,d,c)}throw new H(`Graph.${i}: too many arguments (expecting 1, 2 or 3 and got ${arguments.length}).`)}};let o="map"+t[0].toUpperCase()+t.slice(1);n.prototype[o]=function(){let u=Array.prototype.slice.call(arguments),d=u.pop(),c;if(u.length===0){let h=0;e!=="directed"&&(h+=this.undirectedSize),e!=="undirected"&&(h+=this.directedSize),c=new Array(h);let f=0;u.push((g,m,v,p,b,y,_)=>{c[f++]=d(g,m,v,p,b,y,_)})}else c=[],u.push((h,f,g,m,v,p,b)=>{c.push(d(h,f,g,m,v,p,b))});return this[i].apply(this,u),c};let s="filter"+t[0].toUpperCase()+t.slice(1);n.prototype[s]=function(){let u=Array.prototype.slice.call(arguments),d=u.pop(),c=[];return u.push((h,f,g,m,v,p,b)=>{d(h,f,g,m,v,p,b)&&c.push(h)}),this[i].apply(this,u),c};let l="reduce"+t[0].toUpperCase()+t.slice(1);n.prototype[l]=function(){let u=Array.prototype.slice.call(arguments);if(u.length<2||u.length>4)throw new H(`Graph.${l}: invalid number of arguments (expecting 2, 3 or 4 and got ${u.length}).`);if(typeof u[u.length-1]=="function"&&typeof u[u.length-2]!="function")throw new H(`Graph.${l}: missing initial value. You must provide it because the callback takes more than one argument and we cannot infer the initial value from the first iteration, as you could with a simple array.`);let d,c;u.length===2?(d=u[0],c=u[1],u=[]):u.length===3?(d=u[1],c=u[2],u=[u[0]]):u.length===4&&(d=u[2],c=u[3],u=[u[0],u[1]]);let h=c;return u.push((f,g,m,v,p,b,y)=>{h=d(h,f,g,m,v,p,b,y)}),this[i].apply(this,u),h}}function ju(n,a){let{name:t,type:e,direction:r}=a,i="find"+t[0].toUpperCase()+t.slice(1,-1);n.prototype[i]=function(l,u,d){if(e!=="mixed"&&this.type!=="mixed"&&e!==this.type)return!1;if(arguments.length===1)return d=l,wi(!0,this,e,d);if(arguments.length===2){l=""+l,d=u;let c=this._nodes.get(l);if(typeof c>"u")throw new O(`Graph.${i}: could not find the "${l}" node in the graph.`);return Ma(!0,this.multi,e==="mixed"?this.type:e,r,c,d)}if(arguments.length===3){l=""+l,u=""+u;let c=this._nodes.get(l);if(!c)throw new O(`Graph.${i}:  could not find the "${l}" source node in the graph.`);if(!this._nodes.has(u))throw new O(`Graph.${i}:  could not find the "${u}" target node in the graph.`);return Ga(!0,e,this.multi,r,c,u,d)}throw new H(`Graph.${i}: too many arguments (expecting 1, 2 or 3 and got ${arguments.length}).`)};let o="some"+t[0].toUpperCase()+t.slice(1,-1);n.prototype[o]=function(){let l=Array.prototype.slice.call(arguments),u=l.pop();return l.push((c,h,f,g,m,v,p)=>u(c,h,f,g,m,v,p)),!!this[i].apply(this,l)};let s="every"+t[0].toUpperCase()+t.slice(1,-1);n.prototype[s]=function(){let l=Array.prototype.slice.call(arguments),u=l.pop();return l.push((c,h,f,g,m,v,p)=>!u(c,h,f,g,m,v,p)),!this[i].apply(this,l)}}function qu(n,a){let{name:t,type:e,direction:r}=a,i=t.slice(0,-1)+"Entries";n.prototype[i]=function(o,s){if(e!=="mixed"&&this.type!=="mixed"&&e!==this.type)return St();if(!arguments.length)return Bu(this,e);if(arguments.length===1){o=""+o;let l=this._nodes.get(o);if(!l)throw new O(`Graph.${i}: could not find the "${o}" node in the graph.`);return Ou(e,r,l)}if(arguments.length===2){o=""+o,s=""+s;let l=this._nodes.get(o);if(!l)throw new O(`Graph.${i}:  could not find the "${o}" source node in the graph.`);if(!this._nodes.has(s))throw new O(`Graph.${i}:  could not find the "${s}" target node in the graph.`);return Hu(e,r,l,s)}throw new H(`Graph.${i}: too many arguments (expecting 0, 1 or 2 and got ${arguments.length}).`)}}function Xu(n){Fu.forEach(a=>{$u(n,a),Vu(n,a),ju(n,a),qu(n,a)})}var Ku=[{name:"neighbors",type:"mixed"},{name:"inNeighbors",type:"directed",direction:"in"},{name:"outNeighbors",type:"directed",direction:"out"},{name:"inboundNeighbors",type:"mixed",direction:"in"},{name:"outboundNeighbors",type:"mixed",direction:"out"},{name:"directedNeighbors",type:"directed"},{name:"undirectedNeighbors",type:"undirected"}];function In(){this.A=null,this.B=null}In.prototype.wrap=function(n){this.A===null?this.A=n:this.B===null&&(this.B=n)};In.prototype.has=function(n){return this.A!==null&&n in this.A||this.B!==null&&n in this.B};function Zt(n,a,t,e,r){for(let i in e){let o=e[i],s=o.source,l=o.target,u=s===t?l:s;if(a&&a.has(u.key))continue;let d=r(u.key,u.attributes);if(n&&d)return u.key}}function za(n,a,t,e,r){if(a!=="mixed"){if(a==="undirected")return Zt(n,null,e,e.undirected,r);if(typeof t=="string")return Zt(n,null,e,e[t],r)}let i=new In,o;if(a!=="undirected"){if(t!=="out"){if(o=Zt(n,null,e,e.in,r),n&&o)return o;i.wrap(e.in)}if(t!=="in"){if(o=Zt(n,i,e,e.out,r),n&&o)return o;i.wrap(e.out)}}if(a!=="directed"&&(o=Zt(n,i,e,e.undirected,r),n&&o))return o}function Yu(n,a,t){if(n!=="mixed"){if(n==="undirected")return Object.keys(t.undirected);if(typeof a=="string")return Object.keys(t[a])}let e=[];return za(!1,n,a,t,function(r){e.push(r)}),e}function Qt(n,a,t){let e=Object.keys(t),r=e.length,i=0;return{[Symbol.iterator](){return this},next(){let o=null;do{if(i>=r)return n&&n.wrap(t),{done:!0};let s=t[e[i++]],l=s.source,u=s.target;if(o=l===a?u:l,n&&n.has(o.key)){o=null;continue}}while(o===null);return{done:!1,value:{neighbor:o.key,attributes:o.attributes}}}}}function Zu(n,a,t){if(n!=="mixed"){if(n==="undirected")return Qt(null,t,t.undirected);if(typeof a=="string")return Qt(null,t,t[a])}let e=St(),r=new In;return n!=="undirected"&&(a!=="out"&&(e=Be(e,Qt(r,t,t.in))),a!=="in"&&(e=Be(e,Qt(r,t,t.out)))),n!=="directed"&&(e=Be(e,Qt(r,t,t.undirected))),e}function Qu(n,a){let{name:t,type:e,direction:r}=a;n.prototype[t]=function(i){if(e!=="mixed"&&this.type!=="mixed"&&e!==this.type)return[];i=""+i;let o=this._nodes.get(i);if(typeof o>"u")throw new O(`Graph.${t}: could not find the "${i}" node in the graph.`);return Yu(e==="mixed"?this.type:e,r,o)}}function Ju(n,a){let{name:t,type:e,direction:r}=a,i="forEach"+t[0].toUpperCase()+t.slice(1,-1);n.prototype[i]=function(u,d){if(e!=="mixed"&&this.type!=="mixed"&&e!==this.type)return;u=""+u;let c=this._nodes.get(u);if(typeof c>"u")throw new O(`Graph.${i}: could not find the "${u}" node in the graph.`);za(!1,e==="mixed"?this.type:e,r,c,d)};let o="map"+t[0].toUpperCase()+t.slice(1);n.prototype[o]=function(u,d){let c=[];return this[i](u,(h,f)=>{c.push(d(h,f))}),c};let s="filter"+t[0].toUpperCase()+t.slice(1);n.prototype[s]=function(u,d){let c=[];return this[i](u,(h,f)=>{d(h,f)&&c.push(h)}),c};let l="reduce"+t[0].toUpperCase()+t.slice(1);n.prototype[l]=function(u,d,c){if(arguments.length<3)throw new H(`Graph.${l}: missing initial value. You must provide it because the callback takes more than one argument and we cannot infer the initial value from the first iteration, as you could with a simple array.`);let h=c;return this[i](u,(f,g)=>{h=d(h,f,g)}),h}}function ed(n,a){let{name:t,type:e,direction:r}=a,i=t[0].toUpperCase()+t.slice(1,-1),o="find"+i;n.prototype[o]=function(u,d){if(e!=="mixed"&&this.type!=="mixed"&&e!==this.type)return;u=""+u;let c=this._nodes.get(u);if(typeof c>"u")throw new O(`Graph.${o}: could not find the "${u}" node in the graph.`);return za(!0,e==="mixed"?this.type:e,r,c,d)};let s="some"+i;n.prototype[s]=function(u,d){return!!this[o](u,d)};let l="every"+i;n.prototype[l]=function(u,d){return!this[o](u,(h,f)=>!d(h,f))}}function td(n,a){let{name:t,type:e,direction:r}=a,i=t.slice(0,-1)+"Entries";n.prototype[i]=function(o){if(e!=="mixed"&&this.type!=="mixed"&&e!==this.type)return St();o=""+o;let s=this._nodes.get(o);if(typeof s>"u")throw new O(`Graph.${i}: could not find the "${o}" node in the graph.`);return Zu(e==="mixed"?this.type:e,r,s)}}function nd(n){Ku.forEach(a=>{Qu(n,a),Ju(n,a),ed(n,a),td(n,a)})}function Dn(n,a,t,e,r){let i=e._nodes.values(),o=e.type,s,l,u,d,c,h,f;for(;s=i.next(),s.done!==!0;){let g=!1;if(l=s.value,o!=="undirected"){d=l.out;for(u in d){c=d[u];do{if(h=c.target,g=!0,f=r(l.key,h.key,l.attributes,h.attributes,c.key,c.attributes,c.undirected),n&&f)return c;c=c.next}while(c)}}if(o!=="directed"){d=l.undirected;for(u in d)if(!(a&&l.key>u)){c=d[u];do{if(h=c.target,h.key!==u&&(h=c.source),g=!0,f=r(l.key,h.key,l.attributes,h.attributes,c.key,c.attributes,c.undirected),n&&f)return c;c=c.next}while(c)}}if(t&&!g&&(f=r(l.key,null,l.attributes,null,null,null,null),n&&f))return null}}function ad(n,a){let t={key:n};return yi(a.attributes)||(t.attributes=ge({},a.attributes)),t}function rd(n,a,t){let e={key:a,source:t.source.key,target:t.target.key};return yi(t.attributes)||(e.attributes=ge({},t.attributes)),n==="mixed"&&t.undirected&&(e.undirected=!0),e}function id(n){if(!ve(n))throw new H('Graph.import: invalid serialized node. A serialized node should be a plain object with at least a "key" property.');if(!("key"in n))throw new H("Graph.import: serialized node is missing its key.");if("attributes"in n&&(!ve(n.attributes)||n.attributes===null))throw new H("Graph.import: invalid attributes. Attributes should be a plain object, null or omitted.")}function od(n){if(!ve(n))throw new H('Graph.import: invalid serialized edge. A serialized edge should be a plain object with at least a "source" & "target" property.');if(!("source"in n))throw new H("Graph.import: serialized edge is missing its source.");if(!("target"in n))throw new H("Graph.import: serialized edge is missing its target.");if("attributes"in n&&(!ve(n.attributes)||n.attributes===null))throw new H("Graph.import: invalid attributes. Attributes should be a plain object, null or omitted.");if("undirected"in n&&typeof n.undirected!="boolean")throw new H("Graph.import: invalid undirectedness information. Undirected should be boolean or omitted.")}var sd=uu(),ld=new Set(["directed","undirected","mixed"]),vi=new Set(["domain","_events","_eventsCount","_maxListeners"]),ud=[{name:n=>`${n}Edge`,generateKey:!0},{name:n=>`${n}DirectedEdge`,generateKey:!0,type:"directed"},{name:n=>`${n}UndirectedEdge`,generateKey:!0,type:"undirected"},{name:n=>`${n}EdgeWithKey`},{name:n=>`${n}DirectedEdgeWithKey`,type:"directed"},{name:n=>`${n}UndirectedEdgeWithKey`,type:"undirected"}],dd={allowSelfLoops:!0,multi:!1,type:"mixed"};function cd(n,a,t){if(t&&!ve(t))throw new H(`Graph.addNode: invalid attributes. Expecting an object but got "${t}"`);if(a=""+a,t=t||{},n._nodes.has(a))throw new X(`Graph.addNode: the "${a}" node already exist in the graph.`);let e=new n.NodeDataClass(a,t);return n._nodes.set(a,e),n.emit("nodeAdded",{key:a,attributes:t}),e}function mi(n,a,t){let e=new n.NodeDataClass(a,t);return n._nodes.set(a,e),n.emit("nodeAdded",{key:a,attributes:t}),e}function Ri(n,a,t,e,r,i,o,s){if(!e&&n.type==="undirected")throw new X(`Graph.${a}: you cannot add a directed edge to an undirected graph. Use the #.addEdge or #.addUndirectedEdge instead.`);if(e&&n.type==="directed")throw new X(`Graph.${a}: you cannot add an undirected edge to a directed graph. Use the #.addEdge or #.addDirectedEdge instead.`);if(s&&!ve(s))throw new H(`Graph.${a}: invalid attributes. Expecting an object but got "${s}"`);if(i=""+i,o=""+o,s=s||{},!n.allowSelfLoops&&i===o)throw new X(`Graph.${a}: source & target are the same ("${i}"), thus creating a loop explicitly forbidden by this graph 'allowSelfLoops' option set to false.`);let l=n._nodes.get(i),u=n._nodes.get(o);if(!l)throw new O(`Graph.${a}: source node "${i}" not found.`);if(!u)throw new O(`Graph.${a}: target node "${o}" not found.`);let d={key:null,undirected:e,source:i,target:o,attributes:s};if(t)r=n._edgeKeyGenerator();else if(r=""+r,n._edges.has(r))throw new X(`Graph.${a}: the "${r}" edge already exists in the graph.`);if(!n.multi&&(e?typeof l.undirected[o]<"u":typeof l.out[o]<"u"))throw new X(`Graph.${a}: an edge linking "${i}" to "${o}" already exists. If you really want to add multiple edges linking those nodes, you should create a multi graph by using the 'multi' option.`);let c=new Et(e,r,l,u,s);n._edges.set(r,c);let h=i===o;return e?(l.undirectedDegree++,u.undirectedDegree++,h&&(l.undirectedLoops++,n._undirectedSelfLoopCount++)):(l.outDegree++,u.inDegree++,h&&(l.directedLoops++,n._directedSelfLoopCount++)),n.multi?c.attachMulti():c.attach(),e?n._undirectedSize++:n._directedSize++,d.key=r,n.emit("edgeAdded",d),r}function hd(n,a,t,e,r,i,o,s,l){if(!e&&n.type==="undirected")throw new X(`Graph.${a}: you cannot merge/update a directed edge to an undirected graph. Use the #.mergeEdge/#.updateEdge or #.addUndirectedEdge instead.`);if(e&&n.type==="directed")throw new X(`Graph.${a}: you cannot merge/update an undirected edge to a directed graph. Use the #.mergeEdge/#.updateEdge or #.addDirectedEdge instead.`);if(s){if(l){if(typeof s!="function")throw new H(`Graph.${a}: invalid updater function. Expecting a function but got "${s}"`)}else if(!ve(s))throw new H(`Graph.${a}: invalid attributes. Expecting an object but got "${s}"`)}i=""+i,o=""+o;let u;if(l&&(u=s,s=void 0),!n.allowSelfLoops&&i===o)throw new X(`Graph.${a}: source & target are the same ("${i}"), thus creating a loop explicitly forbidden by this graph 'allowSelfLoops' option set to false.`);let d=n._nodes.get(i),c=n._nodes.get(o),h,f;if(!t&&(h=n._edges.get(r),h)){if((h.source.key!==i||h.target.key!==o)&&(!e||h.source.key!==o||h.target.key!==i))throw new X(`Graph.${a}: inconsistency detected when attempting to merge the "${r}" edge with "${i}" source & "${o}" target vs. ("${h.source.key}", "${h.target.key}").`);f=h}if(!f&&!n.multi&&d&&(f=e?d.undirected[o]:d.out[o]),f){let b=[f.key,!1,!1,!1];if(l?!u:!s)return b;if(l){let y=f.attributes;f.attributes=u(y),n.emit("edgeAttributesUpdated",{type:"replace",key:f.key,attributes:f.attributes})}else ge(f.attributes,s),n.emit("edgeAttributesUpdated",{type:"merge",key:f.key,attributes:f.attributes,data:s});return b}s=s||{},l&&u&&(s=u(s));let g={key:null,undirected:e,source:i,target:o,attributes:s};if(t)r=n._edgeKeyGenerator();else if(r=""+r,n._edges.has(r))throw new X(`Graph.${a}: the "${r}" edge already exists in the graph.`);let m=!1,v=!1;d||(d=mi(n,i,{}),m=!0,i===o&&(c=d,v=!0)),c||(c=mi(n,o,{}),v=!0),h=new Et(e,r,d,c,s),n._edges.set(r,h);let p=i===o;return e?(d.undirectedDegree++,c.undirectedDegree++,p&&(d.undirectedLoops++,n._undirectedSelfLoopCount++)):(d.outDegree++,c.inDegree++,p&&(d.directedLoops++,n._directedSelfLoopCount++)),n.multi?h.attachMulti():h.attach(),e?n._undirectedSize++:n._directedSize++,g.key=r,n.emit("edgeAdded",g),[r,!0,m,v]}function Tt(n,a){n._edges.delete(a.key);let{source:t,target:e,attributes:r}=a,i=a.undirected,o=t===e;i?(t.undirectedDegree--,e.undirectedDegree--,o&&(t.undirectedLoops--,n._undirectedSelfLoopCount--)):(t.outDegree--,e.inDegree--,o&&(t.directedLoops--,n._directedSelfLoopCount--)),n.multi?a.detachMulti():a.detach(),i?n._undirectedSize--:n._directedSize--,n.emit("edgeDropped",{key:a.key,attributes:r,source:t.key,target:e.key,undirected:i})}var ie=class n extends bi.EventEmitter{constructor(a){if(super(),a=ge({},dd,a),typeof a.multi!="boolean")throw new H(`Graph.constructor: invalid 'multi' option. Expecting a boolean but got "${a.multi}".`);if(!ld.has(a.type))throw new H(`Graph.constructor: invalid 'type' option. Should be one of "mixed", "directed" or "undirected" but got "${a.type}".`);if(typeof a.allowSelfLoops!="boolean")throw new H(`Graph.constructor: invalid 'allowSelfLoops' option. Expecting a boolean but got "${a.allowSelfLoops}".`);let t=a.type==="mixed"?xi:a.type==="directed"?_i:Ti;Ae(this,"NodeDataClass",t);let e="geid_"+sd()+"_",r=0,i=()=>{let o;do o=e+r++;while(this._edges.has(o));return o};Ae(this,"_attributes",{}),Ae(this,"_nodes",new Map),Ae(this,"_edges",new Map),Ae(this,"_directedSize",0),Ae(this,"_undirectedSize",0),Ae(this,"_directedSelfLoopCount",0),Ae(this,"_undirectedSelfLoopCount",0),Ae(this,"_edgeKeyGenerator",i),Ae(this,"_options",a),vi.forEach(o=>Ae(this,o,this[o])),Ce(this,"order",()=>this._nodes.size),Ce(this,"size",()=>this._edges.size),Ce(this,"directedSize",()=>this._directedSize),Ce(this,"undirectedSize",()=>this._undirectedSize),Ce(this,"selfLoopCount",()=>this._directedSelfLoopCount+this._undirectedSelfLoopCount),Ce(this,"directedSelfLoopCount",()=>this._directedSelfLoopCount),Ce(this,"undirectedSelfLoopCount",()=>this._undirectedSelfLoopCount),Ce(this,"multi",this._options.multi),Ce(this,"type",this._options.type),Ce(this,"allowSelfLoops",this._options.allowSelfLoops),Ce(this,"implementation",()=>"graphology")}_resetInstanceCounters(){this._directedSize=0,this._undirectedSize=0,this._directedSelfLoopCount=0,this._undirectedSelfLoopCount=0}hasNode(a){return this._nodes.has(""+a)}hasDirectedEdge(a,t){if(this.type==="undirected")return!1;if(arguments.length===1){let e=""+a,r=this._edges.get(e);return!!r&&!r.undirected}else if(arguments.length===2){a=""+a,t=""+t;let e=this._nodes.get(a);return e?e.out.hasOwnProperty(t):!1}throw new H(`Graph.hasDirectedEdge: invalid arity (${arguments.length}, instead of 1 or 2). You can either ask for an edge id or for the existence of an edge between a source & a target.`)}hasUndirectedEdge(a,t){if(this.type==="directed")return!1;if(arguments.length===1){let e=""+a,r=this._edges.get(e);return!!r&&r.undirected}else if(arguments.length===2){a=""+a,t=""+t;let e=this._nodes.get(a);return e?e.undirected.hasOwnProperty(t):!1}throw new H(`Graph.hasDirectedEdge: invalid arity (${arguments.length}, instead of 1 or 2). You can either ask for an edge id or for the existence of an edge between a source & a target.`)}hasEdge(a,t){if(arguments.length===1){let e=""+a;return this._edges.has(e)}else if(arguments.length===2){a=""+a,t=""+t;let e=this._nodes.get(a);return e?typeof e.out<"u"&&e.out.hasOwnProperty(t)||typeof e.undirected<"u"&&e.undirected.hasOwnProperty(t):!1}throw new H(`Graph.hasEdge: invalid arity (${arguments.length}, instead of 1 or 2). You can either ask for an edge id or for the existence of an edge between a source & a target.`)}directedEdge(a,t){if(this.type==="undirected")return;if(a=""+a,t=""+t,this.multi)throw new X("Graph.directedEdge: this method is irrelevant with multigraphs since there might be multiple edges between source & target. See #.directedEdges instead.");let e=this._nodes.get(a);if(!e)throw new O(`Graph.directedEdge: could not find the "${a}" source node in the graph.`);if(!this._nodes.has(t))throw new O(`Graph.directedEdge: could not find the "${t}" target node in the graph.`);let r=e.out&&e.out[t]||void 0;if(r)return r.key}undirectedEdge(a,t){if(this.type==="directed")return;if(a=""+a,t=""+t,this.multi)throw new X("Graph.undirectedEdge: this method is irrelevant with multigraphs since there might be multiple edges between source & target. See #.undirectedEdges instead.");let e=this._nodes.get(a);if(!e)throw new O(`Graph.undirectedEdge: could not find the "${a}" source node in the graph.`);if(!this._nodes.has(t))throw new O(`Graph.undirectedEdge: could not find the "${t}" target node in the graph.`);let r=e.undirected&&e.undirected[t]||void 0;if(r)return r.key}edge(a,t){if(this.multi)throw new X("Graph.edge: this method is irrelevant with multigraphs since there might be multiple edges between source & target. See #.edges instead.");a=""+a,t=""+t;let e=this._nodes.get(a);if(!e)throw new O(`Graph.edge: could not find the "${a}" source node in the graph.`);if(!this._nodes.has(t))throw new O(`Graph.edge: could not find the "${t}" target node in the graph.`);let r=e.out&&e.out[t]||e.undirected&&e.undirected[t]||void 0;if(r)return r.key}areDirectedNeighbors(a,t){a=""+a,t=""+t;let e=this._nodes.get(a);if(!e)throw new O(`Graph.areDirectedNeighbors: could not find the "${a}" node in the graph.`);return this.type==="undirected"?!1:t in e.in||t in e.out}areOutNeighbors(a,t){a=""+a,t=""+t;let e=this._nodes.get(a);if(!e)throw new O(`Graph.areOutNeighbors: could not find the "${a}" node in the graph.`);return this.type==="undirected"?!1:t in e.out}areInNeighbors(a,t){a=""+a,t=""+t;let e=this._nodes.get(a);if(!e)throw new O(`Graph.areInNeighbors: could not find the "${a}" node in the graph.`);return this.type==="undirected"?!1:t in e.in}areUndirectedNeighbors(a,t){a=""+a,t=""+t;let e=this._nodes.get(a);if(!e)throw new O(`Graph.areUndirectedNeighbors: could not find the "${a}" node in the graph.`);return this.type==="directed"?!1:t in e.undirected}areNeighbors(a,t){a=""+a,t=""+t;let e=this._nodes.get(a);if(!e)throw new O(`Graph.areNeighbors: could not find the "${a}" node in the graph.`);return this.type!=="undirected"&&(t in e.in||t in e.out)||this.type!=="directed"&&t in e.undirected}areInboundNeighbors(a,t){a=""+a,t=""+t;let e=this._nodes.get(a);if(!e)throw new O(`Graph.areInboundNeighbors: could not find the "${a}" node in the graph.`);return this.type!=="undirected"&&t in e.in||this.type!=="directed"&&t in e.undirected}areOutboundNeighbors(a,t){a=""+a,t=""+t;let e=this._nodes.get(a);if(!e)throw new O(`Graph.areOutboundNeighbors: could not find the "${a}" node in the graph.`);return this.type!=="undirected"&&t in e.out||this.type!=="directed"&&t in e.undirected}inDegree(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.inDegree: could not find the "${a}" node in the graph.`);return this.type==="undirected"?0:t.inDegree}outDegree(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.outDegree: could not find the "${a}" node in the graph.`);return this.type==="undirected"?0:t.outDegree}directedDegree(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.directedDegree: could not find the "${a}" node in the graph.`);return this.type==="undirected"?0:t.inDegree+t.outDegree}undirectedDegree(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.undirectedDegree: could not find the "${a}" node in the graph.`);return this.type==="directed"?0:t.undirectedDegree}inboundDegree(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.inboundDegree: could not find the "${a}" node in the graph.`);let e=0;return this.type!=="directed"&&(e+=t.undirectedDegree),this.type!=="undirected"&&(e+=t.inDegree),e}outboundDegree(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.outboundDegree: could not find the "${a}" node in the graph.`);let e=0;return this.type!=="directed"&&(e+=t.undirectedDegree),this.type!=="undirected"&&(e+=t.outDegree),e}degree(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.degree: could not find the "${a}" node in the graph.`);let e=0;return this.type!=="directed"&&(e+=t.undirectedDegree),this.type!=="undirected"&&(e+=t.inDegree+t.outDegree),e}inDegreeWithoutSelfLoops(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.inDegreeWithoutSelfLoops: could not find the "${a}" node in the graph.`);return this.type==="undirected"?0:t.inDegree-t.directedLoops}outDegreeWithoutSelfLoops(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.outDegreeWithoutSelfLoops: could not find the "${a}" node in the graph.`);return this.type==="undirected"?0:t.outDegree-t.directedLoops}directedDegreeWithoutSelfLoops(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.directedDegreeWithoutSelfLoops: could not find the "${a}" node in the graph.`);return this.type==="undirected"?0:t.inDegree+t.outDegree-t.directedLoops*2}undirectedDegreeWithoutSelfLoops(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.undirectedDegreeWithoutSelfLoops: could not find the "${a}" node in the graph.`);return this.type==="directed"?0:t.undirectedDegree-t.undirectedLoops*2}inboundDegreeWithoutSelfLoops(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.inboundDegreeWithoutSelfLoops: could not find the "${a}" node in the graph.`);let e=0,r=0;return this.type!=="directed"&&(e+=t.undirectedDegree,r+=t.undirectedLoops*2),this.type!=="undirected"&&(e+=t.inDegree,r+=t.directedLoops),e-r}outboundDegreeWithoutSelfLoops(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.outboundDegreeWithoutSelfLoops: could not find the "${a}" node in the graph.`);let e=0,r=0;return this.type!=="directed"&&(e+=t.undirectedDegree,r+=t.undirectedLoops*2),this.type!=="undirected"&&(e+=t.outDegree,r+=t.directedLoops),e-r}degreeWithoutSelfLoops(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.degreeWithoutSelfLoops: could not find the "${a}" node in the graph.`);let e=0,r=0;return this.type!=="directed"&&(e+=t.undirectedDegree,r+=t.undirectedLoops*2),this.type!=="undirected"&&(e+=t.inDegree+t.outDegree,r+=t.directedLoops*2),e-r}source(a){a=""+a;let t=this._edges.get(a);if(!t)throw new O(`Graph.source: could not find the "${a}" edge in the graph.`);return t.source.key}target(a){a=""+a;let t=this._edges.get(a);if(!t)throw new O(`Graph.target: could not find the "${a}" edge in the graph.`);return t.target.key}extremities(a){a=""+a;let t=this._edges.get(a);if(!t)throw new O(`Graph.extremities: could not find the "${a}" edge in the graph.`);return[t.source.key,t.target.key]}opposite(a,t){a=""+a,t=""+t;let e=this._edges.get(t);if(!e)throw new O(`Graph.opposite: could not find the "${t}" edge in the graph.`);let r=e.source.key,i=e.target.key;if(a===r)return i;if(a===i)return r;throw new O(`Graph.opposite: the "${a}" node is not attached to the "${t}" edge (${r}, ${i}).`)}hasExtremity(a,t){a=""+a,t=""+t;let e=this._edges.get(a);if(!e)throw new O(`Graph.hasExtremity: could not find the "${a}" edge in the graph.`);return e.source.key===t||e.target.key===t}isUndirected(a){a=""+a;let t=this._edges.get(a);if(!t)throw new O(`Graph.isUndirected: could not find the "${a}" edge in the graph.`);return t.undirected}isDirected(a){a=""+a;let t=this._edges.get(a);if(!t)throw new O(`Graph.isDirected: could not find the "${a}" edge in the graph.`);return!t.undirected}isSelfLoop(a){a=""+a;let t=this._edges.get(a);if(!t)throw new O(`Graph.isSelfLoop: could not find the "${a}" edge in the graph.`);return t.source===t.target}addNode(a,t){return cd(this,a,t).key}mergeNode(a,t){if(t&&!ve(t))throw new H(`Graph.mergeNode: invalid attributes. Expecting an object but got "${t}"`);a=""+a,t=t||{};let e=this._nodes.get(a);return e?(t&&(ge(e.attributes,t),this.emit("nodeAttributesUpdated",{type:"merge",key:a,attributes:e.attributes,data:t})),[a,!1]):(e=new this.NodeDataClass(a,t),this._nodes.set(a,e),this.emit("nodeAdded",{key:a,attributes:t}),[a,!0])}updateNode(a,t){if(t&&typeof t!="function")throw new H(`Graph.updateNode: invalid updater function. Expecting a function but got "${t}"`);a=""+a;let e=this._nodes.get(a);if(e){if(t){let i=e.attributes;e.attributes=t(i),this.emit("nodeAttributesUpdated",{type:"replace",key:a,attributes:e.attributes})}return[a,!1]}let r=t?t({}):{};return e=new this.NodeDataClass(a,r),this._nodes.set(a,e),this.emit("nodeAdded",{key:a,attributes:r}),[a,!0]}dropNode(a){a=""+a;let t=this._nodes.get(a);if(!t)throw new O(`Graph.dropNode: could not find the "${a}" node in the graph.`);let e;if(this.type!=="undirected"){for(let r in t.out){e=t.out[r];do Tt(this,e),e=e.next;while(e)}for(let r in t.in){e=t.in[r];do Tt(this,e),e=e.next;while(e)}}if(this.type!=="directed")for(let r in t.undirected){e=t.undirected[r];do Tt(this,e),e=e.next;while(e)}this._nodes.delete(a),this.emit("nodeDropped",{key:a,attributes:t.attributes})}dropEdge(a){let t;if(arguments.length>1){let e=""+arguments[0],r=""+arguments[1];if(t=we(this,e,r,this.type),!t)throw new O(`Graph.dropEdge: could not find the "${e}" -> "${r}" edge in the graph.`)}else if(a=""+a,t=this._edges.get(a),!t)throw new O(`Graph.dropEdge: could not find the "${a}" edge in the graph.`);return Tt(this,t),this}dropDirectedEdge(a,t){if(arguments.length<2)throw new X("Graph.dropDirectedEdge: it does not make sense to try and drop a directed edge by key. What if the edge with this key is undirected? Use #.dropEdge for this purpose instead.");if(this.multi)throw new X("Graph.dropDirectedEdge: cannot use a {source,target} combo when dropping an edge in a MultiGraph since we cannot infer the one you want to delete as there could be multiple ones.");a=""+a,t=""+t;let e=we(this,a,t,"directed");if(!e)throw new O(`Graph.dropDirectedEdge: could not find a "${a}" -> "${t}" edge in the graph.`);return Tt(this,e),this}dropUndirectedEdge(a,t){if(arguments.length<2)throw new X("Graph.dropUndirectedEdge: it does not make sense to drop a directed edge by key. What if the edge with this key is undirected? Use #.dropEdge for this purpose instead.");if(this.multi)throw new X("Graph.dropUndirectedEdge: cannot use a {source,target} combo when dropping an edge in a MultiGraph since we cannot infer the one you want to delete as there could be multiple ones.");let e=we(this,a,t,"undirected");if(!e)throw new O(`Graph.dropUndirectedEdge: could not find a "${a}" -> "${t}" edge in the graph.`);return Tt(this,e),this}clear(){this._edges.clear(),this._nodes.clear(),this._resetInstanceCounters(),this.emit("cleared")}clearEdges(){let a=this._nodes.values(),t;for(;t=a.next(),t.done!==!0;)t.value.clear();this._edges.clear(),this._resetInstanceCounters(),this.emit("edgesCleared")}getAttribute(a){return this._attributes[a]}getAttributes(){return this._attributes}hasAttribute(a){return this._attributes.hasOwnProperty(a)}setAttribute(a,t){return this._attributes[a]=t,this.emit("attributesUpdated",{type:"set",attributes:this._attributes,name:a}),this}updateAttribute(a,t){if(typeof t!="function")throw new H("Graph.updateAttribute: updater should be a function.");let e=this._attributes[a];return this._attributes[a]=t(e),this.emit("attributesUpdated",{type:"set",attributes:this._attributes,name:a}),this}removeAttribute(a){return delete this._attributes[a],this.emit("attributesUpdated",{type:"remove",attributes:this._attributes,name:a}),this}replaceAttributes(a){if(!ve(a))throw new H("Graph.replaceAttributes: provided attributes are not a plain object.");return this._attributes=a,this.emit("attributesUpdated",{type:"replace",attributes:this._attributes}),this}mergeAttributes(a){if(!ve(a))throw new H("Graph.mergeAttributes: provided attributes are not a plain object.");return ge(this._attributes,a),this.emit("attributesUpdated",{type:"merge",attributes:this._attributes,data:a}),this}updateAttributes(a){if(typeof a!="function")throw new H("Graph.updateAttributes: provided updater is not a function.");return this._attributes=a(this._attributes),this.emit("attributesUpdated",{type:"update",attributes:this._attributes}),this}updateEachNodeAttributes(a,t){if(typeof a!="function")throw new H("Graph.updateEachNodeAttributes: expecting an updater function.");if(t&&!pi(t))throw new H("Graph.updateEachNodeAttributes: invalid hints. Expecting an object having the following shape: {attributes?: [string]}");let e=this._nodes.values(),r,i;for(;r=e.next(),r.done!==!0;)i=r.value,i.attributes=a(i.key,i.attributes);this.emit("eachNodeAttributesUpdated",{hints:t||null})}updateEachEdgeAttributes(a,t){if(typeof a!="function")throw new H("Graph.updateEachEdgeAttributes: expecting an updater function.");if(t&&!pi(t))throw new H("Graph.updateEachEdgeAttributes: invalid hints. Expecting an object having the following shape: {attributes?: [string]}");let e=this._edges.values(),r,i,o,s;for(;r=e.next(),r.done!==!0;)i=r.value,o=i.source,s=i.target,i.attributes=a(i.key,i.attributes,o.key,s.key,o.attributes,s.attributes,i.undirected);this.emit("eachEdgeAttributesUpdated",{hints:t||null})}forEachAdjacencyEntry(a){if(typeof a!="function")throw new H("Graph.forEachAdjacencyEntry: expecting a callback.");Dn(!1,!1,!1,this,a)}forEachAdjacencyEntryWithOrphans(a){if(typeof a!="function")throw new H("Graph.forEachAdjacencyEntryWithOrphans: expecting a callback.");Dn(!1,!1,!0,this,a)}forEachAssymetricAdjacencyEntry(a){if(typeof a!="function")throw new H("Graph.forEachAssymetricAdjacencyEntry: expecting a callback.");Dn(!1,!0,!1,this,a)}forEachAssymetricAdjacencyEntryWithOrphans(a){if(typeof a!="function")throw new H("Graph.forEachAssymetricAdjacencyEntryWithOrphans: expecting a callback.");Dn(!1,!0,!0,this,a)}nodes(){return Array.from(this._nodes.keys())}forEachNode(a){if(typeof a!="function")throw new H("Graph.forEachNode: expecting a callback.");let t=this._nodes.values(),e,r;for(;e=t.next(),e.done!==!0;)r=e.value,a(r.key,r.attributes)}findNode(a){if(typeof a!="function")throw new H("Graph.findNode: expecting a callback.");let t=this._nodes.values(),e,r;for(;e=t.next(),e.done!==!0;)if(r=e.value,a(r.key,r.attributes))return r.key}mapNodes(a){if(typeof a!="function")throw new H("Graph.mapNode: expecting a callback.");let t=this._nodes.values(),e,r,i=new Array(this.order),o=0;for(;e=t.next(),e.done!==!0;)r=e.value,i[o++]=a(r.key,r.attributes);return i}someNode(a){if(typeof a!="function")throw new H("Graph.someNode: expecting a callback.");let t=this._nodes.values(),e,r;for(;e=t.next(),e.done!==!0;)if(r=e.value,a(r.key,r.attributes))return!0;return!1}everyNode(a){if(typeof a!="function")throw new H("Graph.everyNode: expecting a callback.");let t=this._nodes.values(),e,r;for(;e=t.next(),e.done!==!0;)if(r=e.value,!a(r.key,r.attributes))return!1;return!0}filterNodes(a){if(typeof a!="function")throw new H("Graph.filterNodes: expecting a callback.");let t=this._nodes.values(),e,r,i=[];for(;e=t.next(),e.done!==!0;)r=e.value,a(r.key,r.attributes)&&i.push(r.key);return i}reduceNodes(a,t){if(typeof a!="function")throw new H("Graph.reduceNodes: expecting a callback.");if(arguments.length<2)throw new H("Graph.reduceNodes: missing initial value. You must provide it because the callback takes more than one argument and we cannot infer the initial value from the first iteration, as you could with a simple array.");let e=t,r=this._nodes.values(),i,o;for(;i=r.next(),i.done!==!0;)o=i.value,e=a(e,o.key,o.attributes);return e}nodeEntries(){let a=this._nodes.values();return{[Symbol.iterator](){return this},next(){let t=a.next();if(t.done)return t;let e=t.value;return{value:{node:e.key,attributes:e.attributes},done:!1}}}}export(){let a=new Array(this._nodes.size),t=0;this._nodes.forEach((r,i)=>{a[t++]=ad(i,r)});let e=new Array(this._edges.size);return t=0,this._edges.forEach((r,i)=>{e[t++]=rd(this.type,i,r)}),{options:{type:this.type,multi:this.multi,allowSelfLoops:this.allowSelfLoops},attributes:this.getAttributes(),nodes:a,edges:e}}import(a,t=!1){if(a instanceof n)return a.forEachNode((l,u)=>{t?this.mergeNode(l,u):this.addNode(l,u)}),a.forEachEdge((l,u,d,c,h,f,g)=>{t?g?this.mergeUndirectedEdgeWithKey(l,d,c,u):this.mergeDirectedEdgeWithKey(l,d,c,u):g?this.addUndirectedEdgeWithKey(l,d,c,u):this.addDirectedEdgeWithKey(l,d,c,u)}),this;if(!ve(a))throw new H("Graph.import: invalid argument. Expecting a serialized graph or, alternatively, a Graph instance.");if(a.attributes){if(!ve(a.attributes))throw new H("Graph.import: invalid attributes. Expecting a plain object.");t?this.mergeAttributes(a.attributes):this.replaceAttributes(a.attributes)}let e,r,i,o,s;if(a.nodes){if(i=a.nodes,!Array.isArray(i))throw new H("Graph.import: invalid nodes. Expecting an array.");for(e=0,r=i.length;e<r;e++){o=i[e],id(o);let{key:l,attributes:u}=o;t?this.mergeNode(l,u):this.addNode(l,u)}}if(a.edges){let l=!1;if(this.type==="undirected"&&(l=!0),i=a.edges,!Array.isArray(i))throw new H("Graph.import: invalid edges. Expecting an array.");for(e=0,r=i.length;e<r;e++){s=i[e],od(s);let{source:u,target:d,attributes:c,undirected:h=l}=s,f;"key"in s?(f=t?h?this.mergeUndirectedEdgeWithKey:this.mergeDirectedEdgeWithKey:h?this.addUndirectedEdgeWithKey:this.addDirectedEdgeWithKey,f.call(this,s.key,u,d,c)):(f=t?h?this.mergeUndirectedEdge:this.mergeDirectedEdge:h?this.addUndirectedEdge:this.addDirectedEdge,f.call(this,u,d,c))}}return this}nullCopy(a){let t=new n(ge({},this._options,a));return t.replaceAttributes(ge({},this.getAttributes())),t}emptyCopy(a){let t=this.nullCopy(a);return this._nodes.forEach((e,r)=>{let i=ge({},e.attributes);e=new t.NodeDataClass(r,i),t._nodes.set(r,e)}),t}copy(a){if(a=a||{},typeof a.type=="string"&&a.type!==this.type&&a.type!=="mixed")throw new X(`Graph.copy: cannot create an incompatible copy from "${this.type}" type to "${a.type}" because this would mean losing information about the current graph.`);if(typeof a.multi=="boolean"&&a.multi!==this.multi&&a.multi!==!0)throw new X("Graph.copy: cannot create an incompatible copy by downgrading a multi graph to a simple one because this would mean losing information about the current graph.");if(typeof a.allowSelfLoops=="boolean"&&a.allowSelfLoops!==this.allowSelfLoops&&a.allowSelfLoops!==!0)throw new X("Graph.copy: cannot create an incompatible copy from a graph allowing self loops to one that does not because this would mean losing information about the current graph.");let t=this.emptyCopy(a),e=this._edges.values(),r,i;for(;r=e.next(),r.done!==!0;)i=r.value,Ri(t,"copy",!1,i.undirected,i.key,i.source.key,i.target.key,ge({},i.attributes));return t}toJSON(){return this.export()}toString(){return"[object Graph]"}inspect(){let a={};this._nodes.forEach((i,o)=>{a[o]=i.attributes});let t={},e={};this._edges.forEach((i,o)=>{let s=i.undirected?"--":"->",l="",u=i.source.key,d=i.target.key,c;i.undirected&&u>d&&(c=u,u=d,d=c);let h=`(${u})${s}(${d})`;o.startsWith("geid_")?this.multi&&(typeof e[h]>"u"?e[h]=0:e[h]++,l+=`${e[h]}. `):l+=`[${o}]: `,l+=h,t[l]=i.attributes});let r={};for(let i in this)this.hasOwnProperty(i)&&!vi.has(i)&&typeof this[i]!="function"&&typeof i!="symbol"&&(r[i]=this[i]);return r.attributes=this._attributes,r.nodes=a,r.edges=t,Ae(r,"constructor",this.constructor),r}};typeof Symbol<"u"&&(ie.prototype[Symbol.for("nodejs.util.inspect.custom")]=ie.prototype.inspect);ud.forEach(n=>{["add","merge","update"].forEach(a=>{let t=n.name(a),e=a==="add"?Ri:hd;n.generateKey?ie.prototype[t]=function(r,i,o){return e(this,t,!0,(n.type||this.type)==="undirected",null,r,i,o,a==="update")}:ie.prototype[t]=function(r,i,o,s){return e(this,t,!1,(n.type||this.type)==="undirected",r,i,o,s,a==="update")}})});_u(ie);Pu(ie);Xu(ie);nd(ie);var Ln=class extends ie{constructor(a){let t=ge({type:"directed"},a);if("multi"in t&&t.multi!==!1)throw new H("DirectedGraph.from: inconsistent indication that the graph should be multi in given options!");if(t.type!=="directed")throw new H('DirectedGraph.from: inconsistent "'+t.type+'" type in given options!');super(t)}},kn=class extends ie{constructor(a){let t=ge({type:"undirected"},a);if("multi"in t&&t.multi!==!1)throw new H("UndirectedGraph.from: inconsistent indication that the graph should be multi in given options!");if(t.type!=="undirected")throw new H('UndirectedGraph.from: inconsistent "'+t.type+'" type in given options!');super(t)}},Cn=class extends ie{constructor(a){let t=ge({multi:!0},a);if("multi"in t&&t.multi!==!0)throw new H("MultiGraph.from: inconsistent indication that the graph should be simple in given options!");super(t)}},Pn=class extends ie{constructor(a){let t=ge({type:"directed",multi:!0},a);if("multi"in t&&t.multi!==!0)throw new H("MultiDirectedGraph.from: inconsistent indication that the graph should be simple in given options!");if(t.type!=="directed")throw new H('MultiDirectedGraph.from: inconsistent "'+t.type+'" type in given options!');super(t)}},Fn=class extends ie{constructor(a){let t=ge({type:"undirected",multi:!0},a);if("multi"in t&&t.multi!==!0)throw new H("MultiUndirectedGraph.from: inconsistent indication that the graph should be simple in given options!");if(t.type!=="undirected")throw new H('MultiUndirectedGraph.from: inconsistent "'+t.type+'" type in given options!');super(t)}};function At(n){n.from=function(a,t){let e=ge({},a.options,t),r=new n(e);return r.import(a),r}}At(ie);At(Ln);At(kn);At(Cn);At(Pn);At(Fn);ie.Graph=ie;ie.DirectedGraph=Ln;ie.UndirectedGraph=kn;ie.MultiGraph=Cn;ie.MultiDirectedGraph=Pn;ie.MultiUndirectedGraph=Fn;ie.InvalidArgumentsGraphError=H;ie.NotFoundGraphError=O;ie.UsageGraphError=X;function Gn(n,a){(a==null||a>n.length)&&(a=n.length);for(var t=0,e=Array(a);t<a;t++)e[t]=n[t];return e}function zn(n,a){if(n){if(typeof n=="string")return Gn(n,a);var t={}.toString.call(n).slice(8,-1);return t==="Object"&&n.constructor&&(t=n.constructor.name),t==="Map"||t==="Set"?Array.from(n):t==="Arguments"||/^(?:Ui|I)nt(?:8|16|32)(?:Clamped)?Array$/.test(t)?Gn(n,a):void 0}}function fd(n){if(Array.isArray(n))return n}function gd(n,a){var t=n==null?null:typeof Symbol<"u"&&n[Symbol.iterator]||n["@@iterator"];if(t!=null){var e,r,i,o,s=[],l=!0,u=!1;try{if(i=(t=t.call(n)).next,a===0){if(Object(t)!==t)return;l=!1}else for(;!(l=(e=i.call(t)).done)&&(s.push(e.value),s.length!==a);l=!0);}catch(d){u=!0,r=d}finally{try{if(!l&&t.return!=null&&(o=t.return(),Object(o)!==o))return}finally{if(u)throw r}}return s}}function pd(){throw new TypeError(`Invalid attempt to destructure non-iterable instance.
In order to be iterable, non-array objects must have a [Symbol.iterator]() method.`)}function re(n,a){return fd(n)||gd(n,a)||zn(n,a)||pd()}function z(n,a){var t=typeof Symbol<"u"&&n[Symbol.iterator]||n["@@iterator"];if(!t){if(Array.isArray(n)||(t=zn(n))||a&&n&&typeof n.length=="number"){t&&(n=t);var e=0,r=function(){};return{s:r,n:function(){return e>=n.length?{done:!0}:{done:!1,value:n[e++]}},e:function(l){throw l},f:r}}throw new TypeError(`Invalid attempt to iterate non-iterable instance.
In order to be iterable, non-array objects must have a [Symbol.iterator]() method.`)}var i,o=!0,s=!1;return{s:function(){t=t.call(n)},n:function(){var l=t.next();return o=l.done,l},e:function(l){s=!0,i=l},f:function(){try{o||t.return==null||t.return()}finally{if(s)throw i}}}}function Re(){return Float32Array.of(1,0,0,0,1,0,0,0,1)}function Nn(n,a,t){return n[0]=a,n[4]=typeof t=="number"?t:a,n}function Di(n,a){var t=Math.sin(a),e=Math.cos(a);return n[0]=e,n[1]=t,n[3]=-t,n[4]=e,n}function Li(n,a,t){return n[6]=a,n[7]=t,n}function Ze(n,a){var t=n[0],e=n[1],r=n[2],i=n[3],o=n[4],s=n[5],l=n[6],u=n[7],d=n[8],c=a[0],h=a[1],f=a[2],g=a[3],m=a[4],v=a[5],p=a[6],b=a[7],y=a[8];return n[0]=c*t+h*i+f*l,n[1]=c*e+h*o+f*u,n[2]=c*r+h*s+f*d,n[3]=g*t+m*i+v*l,n[4]=g*e+m*o+v*u,n[5]=g*r+m*s+v*d,n[6]=p*t+b*i+y*l,n[7]=p*e+b*o+y*u,n[8]=p*r+b*s+y*d,n}function Ba(n,a){var t=Math.cos(a),e=Math.sin(a);return{x:t*n.x+e*n.y,y:-e*n.x+t*n.y}}function Rt(n,a){var t=arguments.length>2&&arguments[2]!==void 0?arguments[2]:1,e=n[0],r=n[1],i=n[3],o=n[4],s=n[6],l=n[7],u=a.x,d=a.y;return{x:u*e+d*i+s*t,y:u*r+d*o+l*t}}function vd(n,a){var t=n.height/n.width,e=a.height/a.width;return t<1&&e>1||t>1&&e<1?1:Math.min(Math.max(e,1/e),Math.max(1/t,t))}function Qe(n,a,t,e,r){var i=n.angle,o=n.ratio,s=n.x,l=n.y,u=a.width,d=a.height,c=Re(),h=Math.min(u,d)-2*e,f=vd(a,t);return r?(Ze(c,Li(Re(),s,l)),Ze(c,Nn(Re(),o)),Ze(c,Di(Re(),i)),Ze(c,Nn(Re(),u/h/2/f,d/h/2/f))):(Ze(c,Nn(Re(),2*(h/u)*f,2*(h/d)*f)),Ze(c,Di(Re(),-i)),Ze(c,Nn(Re(),1/o)),Ze(c,Li(Re(),-s,-l))),c}function ki(n,a,t){var e=Rt(n,{x:Math.cos(a.angle),y:Math.sin(a.angle)},0),r=e.x,i=e.y;return 1/Math.sqrt(Math.pow(r,2)+Math.pow(i,2))/t.width}function Ua(n,a,t,e,r){var i=Math.floor(a/r*e),o=Math.floor(n.drawingBufferHeight/r-t/r*e);return[i,o]}var tn={black:"#000000",silver:"#C0C0C0",gray:"#808080",grey:"#808080",white:"#FFFFFF",maroon:"#800000",red:"#FF0000",purple:"#800080",fuchsia:"#FF00FF",green:"#008000",lime:"#00FF00",olive:"#808000",yellow:"#FFFF00",navy:"#000080",blue:"#0000FF",teal:"#008080",aqua:"#00FFFF",darkblue:"#00008B",mediumblue:"#0000CD",darkgreen:"#006400",darkcyan:"#008B8B",deepskyblue:"#00BFFF",darkturquoise:"#00CED1",mediumspringgreen:"#00FA9A",springgreen:"#00FF7F",cyan:"#00FFFF",midnightblue:"#191970",dodgerblue:"#1E90FF",lightseagreen:"#20B2AA",forestgreen:"#228B22",seagreen:"#2E8B57",darkslategray:"#2F4F4F",darkslategrey:"#2F4F4F",limegreen:"#32CD32",mediumseagreen:"#3CB371",turquoise:"#40E0D0",royalblue:"#4169E1",steelblue:"#4682B4",darkslateblue:"#483D8B",mediumturquoise:"#48D1CC",indigo:"#4B0082",darkolivegreen:"#556B2F",cadetblue:"#5F9EA0",cornflowerblue:"#6495ED",rebeccapurple:"#663399",mediumaquamarine:"#66CDAA",dimgray:"#696969",dimgrey:"#696969",slateblue:"#6A5ACD",olivedrab:"#6B8E23",slategray:"#708090",slategrey:"#708090",lightslategray:"#778899",lightslategrey:"#778899",mediumslateblue:"#7B68EE",lawngreen:"#7CFC00",chartreuse:"#7FFF00",aquamarine:"#7FFFD4",skyblue:"#87CEEB",lightskyblue:"#87CEFA",blueviolet:"#8A2BE2",darkred:"#8B0000",darkmagenta:"#8B008B",saddlebrown:"#8B4513",darkseagreen:"#8FBC8F",lightgreen:"#90EE90",mediumpurple:"#9370DB",darkviolet:"#9400D3",palegreen:"#98FB98",darkorchid:"#9932CC",yellowgreen:"#9ACD32",sienna:"#A0522D",brown:"#A52A2A",darkgray:"#A9A9A9",darkgrey:"#A9A9A9",lightblue:"#ADD8E6",greenyellow:"#ADFF2F",paleturquoise:"#AFEEEE",lightsteelblue:"#B0C4DE",powderblue:"#B0E0E6",firebrick:"#B22222",darkgoldenrod:"#B8860B",mediumorchid:"#BA55D3",rosybrown:"#BC8F8F",darkkhaki:"#BDB76B",mediumvioletred:"#C71585",indianred:"#CD5C5C",peru:"#CD853F",chocolate:"#D2691E",tan:"#D2B48C",lightgray:"#D3D3D3",lightgrey:"#D3D3D3",thistle:"#D8BFD8",orchid:"#DA70D6",goldenrod:"#DAA520",palevioletred:"#DB7093",crimson:"#DC143C",gainsboro:"#DCDCDC",plum:"#DDA0DD",burlywood:"#DEB887",lightcyan:"#E0FFFF",lavender:"#E6E6FA",darksalmon:"#E9967A",violet:"#EE82EE",palegoldenrod:"#EEE8AA",lightcoral:"#F08080",khaki:"#F0E68C",aliceblue:"#F0F8FF",honeydew:"#F0FFF0",azure:"#F0FFFF",sandybrown:"#F4A460",wheat:"#F5DEB3",beige:"#F5F5DC",whitesmoke:"#F5F5F5",mintcream:"#F5FFFA",ghostwhite:"#F8F8FF",salmon:"#FA8072",antiquewhite:"#FAEBD7",linen:"#FAF0E6",lightgoldenrodyellow:"#FAFAD2",oldlace:"#FDF5E6",magenta:"#FF00FF",deeppink:"#FF1493",orangered:"#FF4500",tomato:"#FF6347",hotpink:"#FF69B4",coral:"#FF7F50",darkorange:"#FF8C00",lightsalmon:"#FFA07A",orange:"#FFA500",lightpink:"#FFB6C1",pink:"#FFC0CB",gold:"#FFD700",peachpuff:"#FFDAB9",navajowhite:"#FFDEAD",moccasin:"#FFE4B5",bisque:"#FFE4C4",mistyrose:"#FFE4E1",blanchedalmond:"#FFEBCD",papayawhip:"#FFEFD5",lavenderblush:"#FFF0F5",seashell:"#FFF5EE",cornsilk:"#FFF8DC",lemonchiffon:"#FFFACD",floralwhite:"#FFFAF0",snow:"#FFFAFA",lightyellow:"#FFFFE0",ivory:"#FFFFF0"},Ci=new Int8Array(4),Mn=new Int32Array(Ci.buffer,0,1),Pi=new Float32Array(Ci.buffer,0,1),md=/^\s*rgba?\s*\(/,bd=/^\s*rgba?\s*\(\s*([0-9]*)\s*,\s*([0-9]*)\s*,\s*([0-9]*)(?:\s*,\s*(.*)?)?\)\s*$/;function Bn(n){var a=0,t=0,e=0,r=1,i=n.toLowerCase();if(i==="transparent")return{r:0,g:0,b:0,a:0};if(i in tn)return Bn(tn[i]);if(n[0]==="#")n.length===4?(a=parseInt(n.charAt(1)+n.charAt(1),16),t=parseInt(n.charAt(2)+n.charAt(2),16),e=parseInt(n.charAt(3)+n.charAt(3),16)):(a=parseInt(n.charAt(1)+n.charAt(2),16),t=parseInt(n.charAt(3)+n.charAt(4),16),e=parseInt(n.charAt(5)+n.charAt(6),16)),n.length===9&&(r=parseInt(n.charAt(7)+n.charAt(8),16)/255);else if(md.test(n)){var o=n.match(bd);o&&(a=+o[1],t=+o[2],e=+o[3],o[4]&&(r=+o[4]))}return{r:a,g:t,b:e,a:r}}function Fi(n){var a=arguments.length>1&&arguments[1]!==void 0?arguments[1]:!1,t=Bn(n),e=t.r,r=t.g,i=t.b,o=t.a;return a?[e/255*o,r/255*o,i/255*o,o]:[e/255,r/255,i/255,o]}var wt={};for(en in tn)wt[en]=De(tn[en]),wt[tn[en]]=wt[en];var en;function yd(n,a,t,e,r){return Mn[0]=e<<24|t<<16|a<<8|n,r&&(Mn[0]=Mn[0]&4278190079),Pi[0]}function De(n){if(n=n.toLowerCase(),typeof wt[n]<"u")return wt[n];var a=Bn(n),t=a.r,e=a.g,r=a.b,i=a.a;i=i*255|0;var o=yd(t,e,r,i,!0);return wt[n]=o,o}function Je(n,a){Pi[0]=De(n);var t=Mn[0];a&&(t=t|16777216);var e=t&255,r=t>>8&255,i=t>>16&255,o=t>>24&255;return[e,r,i,o]}function Dt(n){var a=n>>>8&255,t=n>>>16&255,e=n>>>24&255,r=n&255;return(r<<24|e<<16|t<<8|a)>>>0}function Oa(n,a,t,e){return(t<<24|a<<16|n<<8|e)>>>0}function Ii(n,a,t,e,r,i){var o=Ua(n,t,e,r,i),s=re(o,2),l=s[0],u=s[1],d=new Uint8Array(4);n.bindFramebuffer(n.FRAMEBUFFER,a),n.readPixels(l,u,1,1,n.RGBA,n.UNSIGNED_BYTE,d);var c=re(d,4),h=c[0],f=c[1],g=c[2],m=c[3];return[h,f,g,m]}function Ni(n){var a=Bn(n),t=a.r,e=a.g,r=a.b,i=a.a,o=(t/255).toFixed(6),s=(e/255).toFixed(6),l=(r/255).toFixed(6),u=i.toFixed(6);return"vec4(".concat(o,", ").concat(s,", ").concat(l,", ").concat(u,")")}function xd(n,a){if(typeof n!="object"||!n)return n;var t;if(typeof Symbol<"u"&&(t=n[Symbol.toPrimitive])!==void 0){var e=t.call(n,a||"default");if(typeof e!="object")return e;throw new TypeError("@@toPrimitive must return a primitive value.")}return(a==="string"?String:Number)(n)}function zi(n){var a=xd(n,"string");return typeof a=="symbol"?a:a+""}function A(n,a,t){return(a=zi(a))in n?Object.defineProperty(n,a,{value:t,enumerable:!0,configurable:!0,writable:!0}):n[a]=t,n}function Mi(n,a){var t=Object.keys(n);if(Object.getOwnPropertySymbols){var e=Object.getOwnPropertySymbols(n);a&&(e=e.filter(function(r){return Object.getOwnPropertyDescriptor(n,r).enumerable})),t.push.apply(t,e)}return t}function U(n){for(var a=1;a<arguments.length;a++){var t=arguments[a]!=null?arguments[a]:{};a%2?Mi(Object(t),!0).forEach(function(e){A(n,e,t[e])}):Object.getOwnPropertyDescriptors?Object.defineProperties(n,Object.getOwnPropertyDescriptors(t)):Mi(Object(t)).forEach(function(e){Object.defineProperty(n,e,Object.getOwnPropertyDescriptor(t,e))})}return n}function J(n,a){if(!(n instanceof a))throw new TypeError("Cannot call a class as a function")}function Gi(n,a){for(var t=0;t<a.length;t++){var e=a[t];e.enumerable=e.enumerable||!1,e.configurable=!0,"value"in e&&(e.writable=!0),Object.defineProperty(n,zi(e.key),e)}}function ee(n,a,t){return a&&Gi(n.prototype,a),t&&Gi(n,t),Object.defineProperty(n,"prototype",{writable:!1}),n}function ot(n){return ot=Object.setPrototypeOf?Object.getPrototypeOf.bind():function(a){return a.__proto__||Object.getPrototypeOf(a)},ot(n)}function Bi(){try{var n=!Boolean.prototype.valueOf.call(Reflect.construct(Boolean,[],function(){}))}catch{}return(Bi=function(){return!!n})()}function _d(n){if(n===void 0)throw new ReferenceError("this hasn't been initialised - super() hasn't been called");return n}function Td(n,a){if(a&&(typeof a=="object"||typeof a=="function"))return a;if(a!==void 0)throw new TypeError("Derived constructors may only return object or undefined");return _d(n)}function le(n,a,t){return a=ot(a),Td(n,Bi()?Reflect.construct(a,t||[],ot(n).constructor):a.apply(n,t))}function Wa(n,a){return Wa=Object.setPrototypeOf?Object.setPrototypeOf.bind():function(t,e){return t.__proto__=e,t},Wa(n,a)}function ue(n,a){if(typeof a!="function"&&a!==null)throw new TypeError("Super expression must either be null or a function");n.prototype=Object.create(a&&a.prototype,{constructor:{value:n,writable:!0,configurable:!0}}),Object.defineProperty(n,"prototype",{writable:!1}),a&&Wa(n,a)}function Sd(n){if(Array.isArray(n))return Gn(n)}function Ed(n){if(typeof Symbol<"u"&&n[Symbol.iterator]!=null||n["@@iterator"]!=null)return Array.from(n)}function Ad(){throw new TypeError(`Invalid attempt to spread non-iterable instance.
In order to be iterable, non-array objects must have a [Symbol.iterator]() method.`)}function q(n){return Sd(n)||Ed(n)||zn(n)||Ad()}function ne(n){"@babel/helpers - typeof";return ne=typeof Symbol=="function"&&typeof Symbol.iterator=="symbol"?function(a){return typeof a}:function(a){return a&&typeof Symbol=="function"&&a.constructor===Symbol&&a!==Symbol.prototype?"symbol":typeof a},ne(n)}function Oe(n){return ne(n)==="object"&&n!==null&&"attribute"in n}function Ui(){var n=`
float sdf_circle(vec2 uv, float size) {
  return length(uv) - size;
}
`;return{name:"circle",glsl:n,uniforms:[]}}function Oi(n){var a,t=WebGL2RenderingContext,e=t.UNSIGNED_BYTE,r=(a=n?.color)!==null&&a!==void 0?a:{attribute:"color"};if(!Oe(r)){var i=r,o=`
vec4 layer_fill() {
  return `.concat(Ni(i),`;
}
`);return{name:"fill",uniforms:[],attributes:[],glsl:o}}var s=r.attribute,l=`
vec4 layer_fill(vec4 v_fillColor) {
  return v_fillColor;
}
`;return{name:"fill",uniforms:[],attributes:[{name:"fillColor",size:4,type:e,normalized:!0,source:s}],glsl:l}}function wd(n,a){if(typeof n=="string"){var t=Fi(n).map(function(u){return u.toFixed(6)}),e=re(t,4),r=e[0],i=e[1],o=e[2],s=e[3];return{glsl:"vec4(".concat(r,", ").concat(i,", ").concat(o,", ").concat(s,")"),attributes:[],needsNodeColors:!1}}if("node"in n&&n.node)return{glsl:n.node==="source"?"v_sourceColor":"v_targetColor",attributes:[],needsNodeColors:!0};var l=n;return{glsl:"v_".concat(a),attributes:[{name:"a_".concat(a),size:4,type:WebGL2RenderingContext.UNSIGNED_BYTE,normalized:!0,source:l.attribute,defaultValue:l.default}],needsNodeColors:!1}}function st(n){var a=n?.color;if(a===void 0){var t=`
// Plain solid color layer
vec4 layer_plain(EdgeContext ctx) {
  return v_color;
}
`;return{name:"plain",glsl:t,uniforms:[],attributes:[]}}var e=wd(a,"plainColor"),r=`
// Plain solid color layer
vec4 layer_plain(EdgeContext ctx) {
  return `.concat(e.glsl,`;
}
`);return{name:"plain",glsl:r,uniforms:[],attributes:e.attributes,needsNodeColors:e.needsNodeColors}}function Wi(){var n=`
// Position at parameter t \u2208 [0, 1]
vec2 path_straight_position(float t, vec2 source, vec2 target) {
  return mix(source, target, t);
}

// Total length of the path (analytical - more efficient than sampling)
float path_straight_length(vec2 source, vec2 target) {
  return length(target - source);
}
`;return{name:"straight",segments:1,minBodyLengthRatio:0,linearParameterization:!0,glsl:n,uniforms:[],attributes:[]}}function Hi(n){var a=n??{},t=a.segments,e=t===void 0?32:t,r=`
const float LOOP_PI = 3.141592653589793;

float loopWorldRadius() {
  float nodeWorldRadius = v_sourceNodeSize * u_correctionRatio / u_sizeRatio;
  return max(v_loopRadius * nodeWorldRadius, 0.001);
}

// Cubic B\xE9zier with P0 = P3 = source.
// Control points extend outward orthogonal to the node surface at exit/entry angles.
vec2 path_loop_position(float t, vec2 source, vec2 target) {
  float R = loopWorldRadius();
  float angle = v_loopAngle + (v_loopFixedOrientation > 0.5 ? u_cameraAngle : 0.0);
  float halfSpread = v_loopSpread * 0.5;

  float exitAngle = angle - halfSpread;
  float entryAngle = angle + halfSpread;

  // Control point distance: at t=0.5 the B\xE9zier reaches 0.75 * cpDist * cos(halfSpread)
  // from source. Solve for cpDist so the loop tip reaches exactly R.
  float cpDist = R / (0.75 * cos(halfSpread));

  vec2 cp1 = source + cpDist * vec2(cos(exitAngle), sin(exitAngle));
  vec2 cp2 = source + cpDist * vec2(cos(entryAngle), sin(entryAngle));

  float u = 1.0 - t;
  vec2 d1 = cp1 - source;
  vec2 d2 = cp2 - source;
  return source + 3.0 * t * u * (u * d1 + t * d2);
}

// Approximate arc length via chord sampling
float path_loop_length(vec2 source, vec2 target) {
  float len = 0.0;
  vec2 prev = path_loop_position(0.0, source, target);
  const int STEPS = 16;
  for (int i = 1; i <= STEPS; i++) {
    float t = float(i) / float(STEPS);
    vec2 cur = path_loop_position(t, source, target);
    len += length(cur - prev);
    prev = cur;
  }
  return len;
}
`;return{name:"loop",segments:e,glsl:r,needsNodeSize:!0,uniforms:[],attributes:[{name:"loopRadius",size:1,type:WebGL2RenderingContext.FLOAT},{name:"loopAngle",size:1,type:WebGL2RenderingContext.FLOAT},{name:"loopSpread",size:1,type:WebGL2RenderingContext.FLOAT},{name:"loopFixedOrientation",size:1,type:WebGL2RenderingContext.FLOAT}],variables:{loopRadius:{type:"number",default:4},loopAngle:{type:"number",default:Math.PI/4},loopSpread:{type:"number",default:80*Math.PI/180},loopFixedOrientation:{type:"number",default:0}},spread:{variable:"loopRadius",compute:function(o){return o+4}}}}var Vv=it(_t());function $i(n){return ne(n)==="object"&&"glsl"in n&&!("attributes"in n)}function Vi(n){return ne(n)==="object"&&"glsl"in n&&!("attributes"in n)}var Lt={shapes:[Ui()],variables:{},layers:[Oi()],label:{},backdrop:{},labelAttachments:{}},kt={paths:[Wi(),Hi()],extremities:[],variables:{},layers:[st()],defaultHead:"none",defaultTail:"none",label:{}},Un=["nodes","topNodes"],On=["edges","topEdges"],Wn=[].concat(On,Un),ji={nodes:Lt,edges:kt,depthLayers:q(Wn)};var Ki=it(_t());var Rd=function(a){return a},Dd=function(a){return a*a},Ld=function(a){return a*(2-a)},kd=function(a){return(a*=2)<1?.5*a*a:-.5*(--a*(a-2)-1)},Cd=function(a){return a*a*a},Pd=function(a){return--a*a*a+1},Fd=function(a){return(a*=2)<1?.5*a*a*a:.5*((a-=2)*a*a+2)},Id=function(a){return a===0?0:Math.pow(2,10*(a-1))},Nd=function(a){return a===1?1:1-Math.pow(2,-10*a)},Md=function(a){return a===0?0:a===1?1:a<.5?Math.pow(2,10*(2*a-1))/2:(2-Math.pow(2,-10*(2*a-1)))/2},Ha={linear:Rd,quadraticIn:Dd,quadraticOut:Ld,quadraticInOut:kd,cubicIn:Cd,cubicOut:Pd,cubicInOut:Fd,exponentialIn:Id,exponentialOut:Nd,exponentialInOut:Md};function Hn(n){return n?typeof n=="function"?n:Ha[n]:Ha.linear}function Va(n){return ne(n)==="object"&&n!==null&&"attribute"in n}function Yi(n){return typeof n=="function"}function ja(n){return ne(n)==="object"&&n!==null&&"when"in n&&typeof n.when=="function"&&"then"in n}function qa(n){return ne(n)==="object"&&n!==null&&"whenState"in n&&"then"in n}function Xa(n){return ne(n)==="object"&&n!==null&&"whenData"in n&&"then"in n}var Gd={isHovered:!1,isLabelHovered:!1,isHidden:!1,isHighlighted:!1,isDragged:!1},zd={isHovered:!1,isLabelHovered:!1,isHidden:!1,isHighlighted:!1,parallelIndex:0,parallelCount:1},Bd={isIdle:!0,isPanning:!1,isZooming:!1,isDragging:!1,hasHovered:!1,hasHighlighted:!1};function Zi(n){return U(U({},Gd),n)}function Qi(n){return U(U({},zd),n)}function Ka(n){return U(U({},Bd),n)}var Ji={x:{attribute:"x"},y:{attribute:"y"},size:{whenState:"isHovered",then:{attribute:"size",defaultValue:12},else:{attribute:"size",defaultValue:10}},color:{attribute:"color",defaultValue:"#666"},label:{attribute:"label"},visibility:{whenState:"isHidden",then:"hidden",else:"visible"},labelVisibility:{whenState:"isHovered",then:"visible",else:"auto"},backdropVisibility:{whenState:"isHovered",then:"visible",else:"hidden"},backdropColor:"#ffffff",backdropShadowColor:"rgba(0, 0, 0, 0.5)",backdropShadowBlur:12,backdropPadding:6},eo={size:{attribute:"size",defaultValue:1},color:{attribute:"color",defaultValue:"#ccc"},label:{attribute:"label"},visibility:{whenState:"isHidden",then:"hidden",else:"visible"}},Ud={nodes:Ji,edges:eo},$n={nodes:U(U({},Ji),{},{depth:{whenState:"isHovered",then:"topNodes",else:"nodes"}}),edges:U(U({},eo),{},{depth:{whenState:["isHighlighted","isHovered"],then:"topEdges",else:"edges"}})};function Od(n){return"min"in n||"max"in n||"minValue"in n||"maxValue"in n||"easing"in n}function Wd(n){return"dict"in n}function an(n,a){return typeof n=="string"?a[n]===!0:Array.isArray(n)?n.every(function(t){return a[t]===!0}):ne(n)==="object"&&n!==null?Object.entries(n).every(function(t){var e=re(t,2),r=e[0],i=e[1];return a[r]===i}):!1}function Hd(n,a){var t=a[n.attribute];return t===void 0?n.defaultValue:t}function $d(n,a,t){var e,r,i,o,s=a[n.attribute];if(s===void 0)return n.defaultValue;var l=Number(s);if(isNaN(l))return n.defaultValue;if(n.min===void 0&&n.max===void 0)return l;var u=(e=n.minValue)!==null&&e!==void 0?e:l,d=(r=n.maxValue)!==null&&r!==void 0?r:l;if(d===u){var c;return(c=n.min)!==null&&c!==void 0?c:l}var h=(l-u)/(d-u);h=Math.max(0,Math.min(1,h));var f=Hn(n.easing);h=f(h);var g=(i=n.min)!==null&&i!==void 0?i:0,m=(o=n.max)!==null&&o!==void 0?o:1;return g+h*(m-g)}function Vd(n,a){var t=a[n.attribute];if(t===void 0)return n.defaultValue;var e=String(t);return e in n.dict?n.dict[e]:n.defaultValue}function jd(n,a,t){return Wd(n)?Vd(n,a):Od(n)?$d(n,a):Hd(n,a)}function Ya(n,a){return typeof n=="string"?!!a[n]:Array.isArray(n)?n.every(function(t){return!!a[t]}):ne(n)==="object"&&n!==null?Object.entries(n).every(function(t){var e=re(t,2),r=e[0],i=e[1];return a[r]===i}):!1}function nn(n,a,t,e,r,i){if(n==null)return i;if(ne(n)!=="object"&&typeof n!="function")return n;if(ja(n)){var o=n.when(a,t,e,r)?n.then:n.else;return o===void 0?i:nn(o,a,t,e,r,i)}if(qa(n)){var s=an(n.whenState,t)?n.then:n.else;return s===void 0?i:nn(s,a,t,e,r,i)}if(Xa(n)){var l=Ya(n.whenData,a)?n.then:n.else;return l===void 0?i:nn(l,a,t,e,r,i)}if(Yi(n)){var u=n(a,t,e,r);return u??i}if(Va(n)){var d=jd(n,a);return d??i}return n}function Pe(n){if(n==null)return"static";if(ja(n))return"graph-state";if(qa(n)){var a=Pe(n.then),t=n.else!==void 0?Pe(n.else):"static";return Le("item-state",Le(a,t))}if(Xa(n)){var e=Pe(n.then),r=n.else!==void 0?Pe(n.else):"static";return Le(e,r)}return Yi(n)?"graph-state":(Va(n),"static")}function Le(n,a){return n==="graph-state"||a==="graph-state"?"graph-state":n==="item-state"||a==="item-state"?"item-state":"static"}function Vn(n){if(!n)return{dependency:"static",xAttribute:null,yAttribute:null};var a=Array.isArray(n)?n:[n],t="static",e=null,r=null,i=z(a),o;try{for(i.s();!(o=i.n()).done;){var s=o.value;if("matchData"in s&&"cases"in s)for(var l=s.cases,u=0,d=Object.values(l);u<d.length;u++)for(var c=d[u],h=0,f=Object.values(c);h<f.length;h++){var g=f[h];t=Le(t,Pe(g))}else if("matchState"in s&&"cases"in s){t=Le(t,"item-state");for(var m=s.cases,v=0,p=Object.values(m);v<p.length;v++)for(var b=p[v],y=0,_=Object.values(b);y<_.length;y++){var x=_[y];t=Le(t,Pe(x))}}else if("when"in s&&"then"in s)t="graph-state";else if("whenState"in s){t=Le(t,"item-state");var T=s.then;if(T&&ne(T)==="object")for(var w=0,S=Object.values(T);w<S.length;w++){var D=S[w];t=Le(t,Pe(D))}var k=s.else;if(k&&ne(k)==="object")for(var R=0,E=Object.values(k);R<E.length;R++){var C=E[R];t=Le(t,Pe(C))}}else if("whenData"in s){var L=s.then;if(L&&ne(L)==="object")for(var I=0,M=Object.values(L);I<M.length;I++){var N=M[I];t=Le(t,Pe(N))}var F=s.else;if(F&&ne(F)==="object")for(var P=0,G=Object.values(F);P<G.length;P++){var V=G[P];t=Le(t,Pe(V))}}else for(var W=0,Z=Object.entries(s);W<Z.length;W++){var j=re(Z[W],2),K=j[0],me=j[1];if(!Qa.has(K)&&(t=Le(t,Pe(me)),(K==="x"||K==="y")&&Va(me))){var fe=me.attribute;K==="x"&&!e&&(e=fe),K==="y"&&!r&&(r=fe)}}}}catch(Se){i.e(Se)}finally{i.f()}return{dependency:t,xAttribute:e,yAttribute:r}}var We={size:10,color:"#666",opacity:1,shape:"circle",rotationAlignment:"viewport",labelRotationAlignment:"viewport",visibility:"visible",depth:"nodes",zIndex:0,label:"",labelColor:"#000",labelSize:12,labelFont:"sans-serif",labelVisibility:"auto",labelPosition:"right",labelAngle:0,labelDepth:"nodes",backdropVisibility:"hidden",backdropColor:"transparent",backdropShadowColor:"transparent",backdropShadowBlur:0,backdropPadding:0,backdropBorderColor:"transparent",backdropBorderWidth:0,backdropCornerRadius:0,backdropLabelPadding:-1,backdropArea:"both",labelAttachment:null,labelAttachmentPlacement:"below"},Za={size:1,color:"#ccc",opacity:1,path:"straight",selfLoopPath:"loop",parallelSpread:.25,tail:"none",head:"none",visibility:"visible",depth:"edges",zIndex:0,label:"",labelColor:"#666",labelVisibility:"auto",labelDepth:"edges"},Qa=new Set(["when","whenState","whenData","then","else"]),qi=Object.keys(We),qd=Object.values(We),Xi=Object.keys(Za),Xd=Object.values(Za);function Ct(n,a,t,e,r,i,o){for(var s in a){var l;if(!Qa.has(s)){var u=(l=n[s])!==null&&l!==void 0?l:o[s];n[s]=nn(a[s],t,e,r,i,u)}}"depth"in a&&!("labelDepth"in a)&&(n.labelDepth=n.depth)}function to(n,a,t,e,r,i,o){var s=z(a),l;try{for(s.s();!(l=s.n()).done;){var u=l.value;if("matchData"in u&&"cases"in u){var d,c=String((d=t[u.matchData])!==null&&d!==void 0?d:""),h=u.cases;c in h&&Ct(n,h[c],t,e,r,i,o)}else if("matchState"in u&&"cases"in u){var f,g=String((f=e[u.matchState])!==null&&f!==void 0?f:""),m=u.cases;g in m&&Ct(n,m[g],t,e,r,i,o)}else if("when"in u&&"then"in u){var v=u.when;if(!v(t,e,r,i))continue;Ct(n,u.then,t,e,r,i,o)}else if("whenState"in u&&"then"in u){if(!an(u.whenState,e))continue;Ct(n,u.then,t,e,r,i,o)}else if("whenData"in u&&"then"in u){if(!Ya(u.whenData,t))continue;Ct(n,u.then,t,e,r,i,o)}else Ct(n,u,t,e,r,i,o)}}catch(p){s.e(p)}finally{s.f()}}function jn(n,a,t,e,r,i){for(var o=i||{},s=o,l=0,u=qi.length;l<u;l++)s[qi[l]]=qd[l];if(s.x=void 0,s.y=void 0,s.labelBackgroundColor=void 0,s.labelBackgroundPadding=void 0,s.labelCursor=void 0,!n){var d,c,h,f,g;return s.x=(d=a.x)!==null&&d!==void 0?d:0,s.y=(c=a.y)!==null&&c!==void 0?c:0,o.size=(h=a.size)!==null&&h!==void 0?h:10,o.color=(f=a.color)!==null&&f!==void 0?f:"#666",o.label=(g=a.label)!==null&&g!==void 0?g:"",o}var m=Array.isArray(n)?n:[n];return to(s,m,a,t,e,r,We),o}function qn(n,a,t,e,r,i){for(var o=i||{},s=o,l=0,u=Xi.length;l<u;l++)s[Xi[l]]=Xd[l];if(!n){var d,c,h;return o.size=(d=a.size)!==null&&d!==void 0?d:1,o.color=(c=a.color)!==null&&c!==void 0?c:"#ccc",o.label=(h=a.label)!==null&&h!==void 0?h:"",o}var f=Array.isArray(n)?n:[n];return to(s,f,a,t,e,r,Za),typeof s.labelPosition=="number"&&(s.labelPosition=void 0),o}function Kd(n,a,t){var e,r;if(n==null)return t;if(typeof n=="function")return(e=n(a))!==null&&e!==void 0?e:t;if(ne(n)==="object"&&"when"in n){var i,o=n,s=o.when(a),l=s?o.then:o.else;return l===void 0?t:typeof l=="function"?(i=l(a))!==null&&i!==void 0?i:t:l??t}if(ne(n)==="object"&&"whenState"in n){var u,d=n,c=an(d.whenState,a),h=c?d.then:d.else;return h===void 0?t:typeof h=="function"?(u=h(a))!==null&&u!==void 0?u:t:h??t}return(r=n)!==null&&r!==void 0?r:t}function Ja(n,a){var t={};if(!n)return t;var e=Array.isArray(n)?n:[n],r=z(e),i;try{for(r.s();!(i=r.n()).done;){var o=i.value;if("when"in o&&"then"in o){var s=o.when(a),l=s?o.then:o.else;l&&ne(l)==="object"&&$a(t,l,a)}else if("whenState"in o&&"then"in o){var u=an(o.whenState,a),d=u?o.then:o.else;d&&ne(d)==="object"&&$a(t,d,a)}else $a(t,o,a)}}catch(c){r.e(c)}finally{r.f()}return t}function $a(n,a,t){for(var e=0,r=Object.entries(a);e<r.length;e++){var i=re(r[e],2),o=i[0],s=i[1];Qa.has(o)||(n[o]=Kd(s,t))}}var rn=(function(n){function a(){var t;return J(this,a),t=le(this,a),t.rawEmitter=t,t}return ue(a,n),ee(a)})(Ki.EventEmitter);var Pt=Ud,er=ji,tr=Lt;var He=Math.PI*2,ro=4,Yd=1.3,Zd=1.9,Qd=.4,Jd=.65,ec=.55,tc=.3,nc=1.4,ac=1e3,nr="u_phase",rc=5.5,ic=1.6,oc=.9,sc=400,no=3e3,lc=.3,ar="wisply.graph.plain",ao=n=>{try{return globalThis[n]?.getItem(ar)==="1"}catch{return!1}},Xn=(n,a=!0)=>{try{a?globalThis[n]?.setItem(ar,"1"):globalThis[n]?.removeItem(ar)}catch{return}},rr={phase:0},Kn={plain:ao("sessionStorage")||ao("localStorage"),trip(){this.plain=!0,Xn("sessionStorage")},pin(){this.trip(),Xn("localStorage")},reset(){this.plain=!1,Xn("sessionStorage",!1),Xn("localStorage",!1)}};function uc(n){return n>no?Math.max(lc,Math.sqrt(no/n)):1}function io(n,a,t=0){let e=oc*Math.max(a,1)/Math.max(n,1);return Math.min(sc,Math.max(ro,rc*uc(t)/(e*ic)))}var Ne=n=>Number.isInteger(n)?n.toFixed(1):String(n);function dc(n=1){let a=Ne(1/ro),t=`
uniform float ${nr};
vec4 layer_halo(vec4 v_fillColor) {
  float d = length(context.uv);
  float own = fract(sin(dot(v_id.xyz, vec3(12.9898, 78.233, 37.719))) * 43758.5453);
  float sway = 1.0 + ${Ne(tc)} * sin(${nr} + own * ${Ne(He)});
  float body = 1.0 - smoothstep(${a} * ${Ne(ec)}, ${a}, d);
  float aura = pow(max(0.0, 1.0 - d), ${Ne(Zd)}) * ${Ne(Yd*n)} * sway;
  vec3 base = v_fillColor.rgb;
  vec3 hot = mix(base, vec3(1.0), ${Ne(Jd)});
  vec3 lit = min(hot * body + base * aura * (1.0 - body), vec3(1.0));
  float a = max(body, aura * ${Ne(Qd)});
  #ifdef PICKING_MODE
  if (d > ${a} * ${Ne(nc)}) context.sdf = ${Ne(ac)};
  #endif
  return vec4(lit / max(a, 0.0001), a * v_fillColor.a);
}`;return{name:"halo",uniforms:[],attributes:[{name:"fillColor",size:4,type:WebGL2RenderingContext.UNSIGNED_BYTE,normalized:!0,source:"color"}],glsl:t,lifecycle:e=>{let r=null;return{beforeRender(){r??=e.getUniformLocation(nr),r&&e.gl.uniform1f(r,rr.phase)}}}}}function ir(n=1){return{...tr,layers:[dc(n)]}}var or=["#4f7cff","#ff3d8b","#12c99b","#ff9f1a","#a259ff","#ff5c39","#1bb8f0","#8bc34a","#e040fb","#00bfa5"],Ft=["#a066ff","#19e3ff","#ffe014","#ff7a1f","#2dff8a","#ff2e6e","#4d7dff","#f2f5ff","#ff4df0","#9dff3d"],oo=["note","project","session"],cc="wisply.graph.",hc=3,fc=15;function so(){try{for(let n of Object.keys(localStorage))n.startsWith(cc)&&localStorage.removeItem(n)}catch{return}}function on(n){return Math.round(Math.min(1,Math.max(0,n))*255).toString(16).padStart(2,"0")}function lo(n,a,t,e,r){n.forEachNode((s,l)=>{let u=t.get(a.get(s)??"");u!==void 0&&!t.has(l.cluster)&&(l.color=u)});let i=on(e[3]),o=`#${on(e[0])}${on(e[1])}${on(e[2])}${on(e[3]*r)}`;n.forEachEdge((s,l,u,d)=>{let c=a.get(u),h=t.get(c??"");c===void 0||c!==a.get(d)?l.color=o:h!==void 0&&(l.color=h+i)})}function gc(n){let a=new Map(n.nodes().map(t=>[t,t]));for(let t=0;t<fc;t++){let e=!1;if(n.forEachNode(r=>{let i=new Map;n.forEachNeighbor(r,l=>{let u=a.get(l);i.set(u,(i.get(u)??0)+1)});let o=a.get(r),s=0;for(let[l,u]of i)(u>s||u===s&&l<o)&&(o=l,s=u);s>0&&o!==a.get(r)&&(a.set(r,o),e=!0)}),!e)break}return a}function pc(n,a){return n.forEachNode((t,e)=>{e.bulk=e.size*a}),a}function uo(n,a,t=1){let e=[1/0,-1/0],r=[1/0,-1/0],i=0;n.forEachNode((s,l)=>{l.deg>0&&i++,e[0]=Math.min(e[0],l.x),e[1]=Math.max(e[1],l.x),r[0]=Math.min(r[0],l.y),r[1]=Math.max(r[1],l.y)});let o=n.order?io(Math.max(e[1]-e[0],r[1]-r[0]),a,i):1;return pc(n,o*t)}function co(n,a,t=or){let e=new ie({type:"undirected",multi:!1,allowSelfLoops:!1}),r=new Array(n.nodes.length).fill(0);for(let[h,f]of n.edges)r[h]++,r[f]++;n.nodes.forEach(([h,f,g,m,v],p)=>{let b=g,y=b==="project"?3+Math.sqrt(r[p])*.5:1.2+Math.sqrt(r[p])*.5;e.mergeNode(h,{label:f||h,tag:"",kind:b,group:m,cluster:"",t:v,x:0,y:0,size:y,bulk:y,color:a,deg:r[p]})});for(let[h,f]of n.edges){let g=n.nodes[h][0],m=n.nodes[f][0];g!==m&&!e.hasEdge(g,m)&&e.addEdge(g,m)}let o=new Set(n.nodes.map(h=>h[3]).filter(Boolean)).size>=2?null:gc(e);e.forEachNode((h,f)=>{f.cluster=o?o.get(h):f.group});let s=new Map;e.forEachNode((h,f)=>s.set(f.cluster,(s.get(f.cluster)??0)+1));let l=[...s.entries()].filter(([h,f])=>h&&f>=hc).sort((h,f)=>f[1]-h[1]||(h[0]<f[0]?-1:1)),u=new Map,d=new Map,c=new Map;return e.forEachNode((h,f)=>{let g=c.get(f.cluster);(g===void 0||f.deg>e.getNodeAttribute(g,"deg"))&&c.set(f.cluster,h)}),l.forEach(([h],f)=>{u.set(h,t[f%t.length]),d.set(h,o?e.getNodeAttribute(c.get(h),"label"):h)}),e.forEachNode((h,f)=>{f.color=u.get(f.cluster)??a}),{g:e,colors:u,names:d}}function sr(n,a,t){let e=new Map;for(let[r,i]of a)e.set(r,{key:r,name:t.get(r)??r,color:i,count:0,hub:"",lead:!1});return n.forEachNode((r,i)=>{let o=e.get(i.cluster);if(!o)return;o.count++;let s=i.label===o.name;o.hub&&(o.lead&&!s||o.lead===s&&n.getNodeAttribute(o.hub,"deg")>=i.deg)||(o.hub=r,o.lead=s)}),[...e.values()]}function lr(n,a){var t=a.size;if(t!==0){var e=n.length;n.length+=t;var r=0;a.forEach(function(i){n[e+r]=i,r++})}}function ho(n){n=n||{};for(var a=0,t=arguments.length<=1?0:arguments.length-1;a<t;a++){var e=a+1<1||arguments.length<=a+1?void 0:arguments[a+1];e&&Object.assign(n,e)}return n}function It(n,a){for(var t in a)if(Object.prototype.hasOwnProperty.call(a,t)&&a[t]!==n[t])return!0;return!1}function fo(n,a){var t=n,e=a;for(var r in t)if(Object.prototype.hasOwnProperty.call(t,r)&&t[r]!==e[r])return!1;for(var i in e)if(Object.prototype.hasOwnProperty.call(e,i)&&e[i]!==t[i])return!1;return!0}function lt(n,a,t){t?n.add(a):n.delete(a)}var po=it(ur());var vo={easing:"quadraticInOut",duration:150};function et(n){return n.labelVisibility==="visible"&&n.visibility!=="hidden"}function dr(n){return n.backdropVisibility==="visible"&&n.visibility!=="hidden"}function Yn(n){return[n.rotationAlignment==="graph"?1:0,n.labelRotationAlignment==="graph"?1:0]}function cr(n,a,t){var e=n[a];if(e)for(var r=0;r<e.length;r++){var i=e[r];if(!(t<i.offset||t>=i.offset+i.count)){if(i.count===1)e.splice(r,1);else if(t===i.offset)i.offset++,i.count--;else if(t===i.offset+i.count-1)i.count--;else{var o=t+1,s=i.offset+i.count-o;i.count=t-i.offset,e.splice(r+1,0,{offset:o,count:s})}return}}}function hr(n,a,t){if(!n[a]){n[a]=[{offset:t,count:1}];return}for(var e=n[a],r=e.length,i=0;i<e.length;i++)if(t<e[i].offset){r=i;break}var o=r>0?e[r-1]:null,s=r<e.length?e[r]:null,l=o&&o.offset+o.count===t,u=s&&t+1===s.offset;l&&u?(o.count+=1+s.count,e.splice(r,1)):l?o.count++:u?(s.offset--,s.count++):e.splice(r,0,{offset:t,count:1})}function mo(n){if(!(0,po.default)(n))throw new Error("Sigma: invalid graph instance.")}function Zn(n){var a=re(n.x,2),t=a[0],e=a[1],r=re(n.y,2),i=r[0],o=r[1],s=Math.max(e-t,o-i),l=(e+t)/2,u=(o+i)/2;(s===0||Math.abs(s)===1/0||isNaN(s))&&(s=1),isNaN(l)&&(l=0),isNaN(u)&&(u=0);var d=function(h){return{x:.5+(h.x-l)/s,y:.5+(h.y-u)/s}};return d.applyTo=function(c){c.x=.5+(c.x-l)/s,c.y=.5+(c.y-u)/s},d.inverse=function(c){return{x:l+s*(c.x-.5),y:u+s*(c.y-.5)}},d.ratio=s,d}var Qn={hideEdgesOnMove:!1,hideLabelsOnMove:!1,renderLabels:!0,renderEdgeLabels:!1,edgeLabelAnchors:"nodeLabels",enableEdgeEvents:!1,nodeLabelEvents:!1,edgeLabelEvents:!1,pickingDownSizingRatio:2,nodePickingPadding:0,edgePickingPadding:4,labelPickingPadding:10,stagePadding:30,minEdgeThickness:1.7,antiAliasingFeather:1,antialiasEdges:!0,antialiasNodes:!0,dragTimeout:100,draggedEventsTolerance:3,inertiaDuration:200,inertiaRatio:3,zoomDuration:250,zoomingRatio:1.7,doubleClickTimeout:300,doubleClickZoomingRatio:2.2,doubleClickZoomingDuration:200,tapMoveTolerance:10,zoomToSizeRatioFunction:Math.sqrt,itemSizesReference:"positions",autoRescale:!0,autoRescaleContent:"positions",enableNodeDrag:!1,getDraggedNodes:function(a){return[a]},dragPositionToAttributes:null,labelDensity:1,labelGridCellSize:100,labelRenderedSizeThreshold:6,labelPixelSnapping:!0,minCameraRatio:null,maxCameraRatio:null,enableCameraZooming:!0,enableCameraPanning:!0,enableCameraRotation:!0,enableCameraMouseRotation:!0,cameraPanBoundaries:null,gestureTarget:"graph",sharedGestureWheelMessage:"Use Ctrl + scroll to zoom the graph",sharedGestureAppleWheelMessage:"Use \u2318 + scroll to zoom the graph",sharedGestureTouchMessage:"Use two fingers to move the graph",allowInvalidContainer:!1,DEBUG_displayPickingLayer:!1,DEBUG_logShaders:!1,DEBUG_logRenderStats:!1,DEBUG_gpuTimerQueries:!1};function Jn(n){if(typeof n.labelDensity!="number"||n.labelDensity<0)throw new Error("Settings: invalid `labelDensity`. Expecting a positive number.");var a=n.minCameraRatio,t=n.maxCameraRatio;if(typeof a=="number"&&typeof t=="number"&&t<a)throw new Error("Settings: invalid camera ratio boundaries. Expecting `maxCameraRatio` to be greater than `minCameraRatio`.")}function bo(n){return ho({},Qn,n)}var vc=new Set(["italic","oblique"]),mc=new Set(["bold","bolder","lighter"]);function ea(n){for(var a="normal",t="normal",e=n.trim(),r=e.split(/\s+/),i=0,o=0;o<r.length;o++){var s=r[o].toLowerCase();if(vc.has(s))t=s,i=o+1;else if(mc.has(s)||/^\d{3}$/.test(s))a=s,i=o+1;else if(s==="normal")i=o+1;else break}var l=r.slice(i).join(" ");return{family:l||e,weight:a,style:t}}function Nt(n,a,t){var e=document.createElement(n);if(a)for(var r in a)e.style[r]=a[r];if(t)for(var i in t)e.setAttribute(i,t[i]);return e}function sn(){return typeof window.devicePixelRatio<"u"?window.devicePixelRatio:1}var Do=it(_t());function bc(n){var a=n.type===WebGL2RenderingContext.FLOAT&&!n.normalized,t=n.type===WebGL2RenderingContext.UNSIGNED_BYTE&&n.size===4&&n.normalized;if(!a&&!t)throw new Error('Attribute "'.concat(n.name,'" is invalid: only non-normalized FLOAT and normalized UNSIGNED_BYTE with size 4 are supported.'));return n.normalized?1:n.size}function fr(n){var a=0;return n.forEach(function(t){return a+=bc(t)}),a}function Lo(n,a,t){var e=n==="VERTEX"?a.VERTEX_SHADER:a.FRAGMENT_SHADER,r=a.createShader(e);if(r===null)throw new Error("loadShader: error while creating the shader");a.shaderSource(r,t),a.compileShader(r);var i=a.getShaderParameter(r,a.COMPILE_STATUS);if(!i){var o=a.getShaderInfoLog(r);throw a.deleteShader(r),new Error(`loadShader: error while compiling the shader:
`.concat(o,`
`).concat(t))}return r}function pr(n,a){return Lo("VERTEX",n,a)}function vr(n,a){return Lo("FRAGMENT",n,a)}function mr(n,a){var t=n.createProgram();if(t===null)throw new Error("loadProgram: error while creating the program.");var e,r;for(e=0,r=a.length;e<r;e++)n.attachShader(t,a[e]);n.linkProgram(t);var i=n.getProgramParameter(t,n.LINK_STATUS);if(!i){var o=n.getProgramInfoLog(t);throw n.deleteProgram(t),new Error("loadProgram: error while linking the program: ".concat(o))}return t}function yo(n){var a=n.gl,t=n.buffer,e=n.program,r=n.vertexShader,i=n.fragmentShader;a.deleteShader(r),a.deleteShader(i),a.deleteProgram(e),a.deleteBuffer(t)}function he(n){return n%1===0?n.toFixed(1):n.toString()}var oa=new Map,ko=new Map,yc=0;function Co(n,a){var t,e=(t=n.variables)===null||t===void 0||(t=t[a.source||a.name.replace(/^a_/,"")])===null||t===void 0?void 0:t.default,r=typeof e=="number"?e:typeof a.defaultValue=="number"?a.defaultValue:0;return he(r)}function sa(n,a,t){var e,r=arguments.length>3&&arguments[3]!==void 0?arguments[3]:function(o){return"v_".concat(o.name.replace(/^a_/,""))},i=[a,t].concat(q(n.uniforms.filter(function(o){return o.type==="float"}).map(function(o){var s;return he((s=o.value)!==null&&s!==void 0?s:0)})),q(((e=n.attributes)!==null&&e!==void 0?e:[]).map(r)));return"sdf_".concat(n.name,"(").concat(i.join(", "),")")}function xc(n){var a,t=n.name,e=n.uniforms.filter(function(o){return o.type==="float"&&o.value!==void 0&&o.value!==0}).map(function(o){return"".concat(o.name.replace("u_",""),"=").concat(o.value)}).sort(),r=((a=n.attributes)!==null&&a!==void 0?a:[]).map(function(o){var s;return"".concat(o.name,"@").concat((s=o.source)!==null&&s!==void 0?s:"","=").concat(Co(n,o))}),i=[].concat(q(e),q(r));return i.length>0&&(t+="#"+i.join("#")),t}function _c(n){var a=xc(n);if(!oa.has(a)){var t={},e=z(n.uniforms),r;try{for(e.s();!(r=e.n()).done;){var i=r.value;i.type==="float"&&i.value!==void 0&&(t[i.name]=i.value)}}catch(o){e.e(o)}finally{e.f()}oa.set(a,{shape:n,uniformValues:t,slug:a}),ko.set(a,yc++)}return a}function hn(n){var a;return(a=ko.get(n))!==null&&a!==void 0?a:-1}function Po(n){var a=[],t=new Set,e=new Set,r=/mat2 rotate2D\(float angle\)\s*\{[^}]+\}/,i=z(n),o;try{for(i.s();!(o=i.n()).done;){var s=o.value;if(!e.has(s.name)){e.add(s.name);var l=s.glsl;r.test(l)&&(t.has("rotate2D")?l=l.replace(r,""):t.add("rotate2D")),a.push(l)}}}catch(u){i.e(u)}finally{i.f()}return a.join(`
`)}function Tc(){return Po(Array.from(oa.values()).map(function(n){return n.shape}))}function Sc(n){var a=Array.from(oa.entries());if(a.length===0)return`
float querySDF(int shapeId, vec2 uv, float size) {
  return length(uv) - size;
}
`;var t=a.map(function(e,r){var i=re(e,2),o=i[0],s=i[1].shape,l=sa(s,"uv","size",function(u){var d=u.name.replace(/^a_/,"");return n!=null&&n.has(d)?"g_".concat(d):Co(s,u)});return"    case ".concat(r,": return ").concat(l,"; // ").concat(o)}).join(`
`);return`
float querySDF(int shapeId, vec2 uv, float size) {
  switch (shapeId) {
`.concat(t,`
    default: return length(uv) - size;
  }
}
`)}function br(n){return Po(n)}function fn(n){return q(new Map(n.flatMap(function(a){return a.uniforms}).map(function(a){return[a.name,a]})).values())}function Ec(n,a){if(n.length===0)return`
void queryNodeSDF(int shapeId, vec2 uv, float size) {
  context.sdf = length(uv) - size;
  context.inradiusFactor = 1.0;
}
`;var t=function(c){return sa(c,"uv","size")},e=function(c){var h,f;return(h=c.inradiusFactorGLSL)!==null&&h!==void 0?h:he((f=c.inradiusFactor)!==null&&f!==void 0?f:1)};if(n.length===1){var r=n[0];return`
void queryNodeSDF(int shapeId, vec2 uv, float size) {
  context.sdf = `.concat(t(r),`;
  context.inradiusFactor = `).concat(e(r),`;
}
`)}var i=n.map(function(d,c){return"    case ".concat(c,": // ").concat(d.name,`
      context.sdf = `).concat(t(d),`;
      context.inradiusFactor = `).concat(e(d),`;
      break;`)}).join(`
`),o=n[0],s="",l="shapeId";if(a&&a.length>1){var u=a.map(function(d,c){return"    case ".concat(d,": return ").concat(c,"; // ").concat(n[c].name)}).join(`
`);s=`
int globalToLocalShapeId(int globalId) {
  switch (globalId) {
`.concat(u,`
    default: return 0;
  }
}
`),l="globalToLocalShapeId(shapeId)"}return"".concat(s,`
void queryNodeSDF(int shapeId, vec2 uv, float size) {
  switch (`).concat(l,`) {
`).concat(i,`
    default:
      context.sdf = `).concat(t(o),`;
      context.inradiusFactor = `).concat(e(o),`;
  }
}
`)}var Gt={right:0,left:1,above:2,below:3,over:4},zt=5,yr=3,Fo=`
float matrixScaleX = length(vec2(u_matrix[0][0], u_matrix[1][0]));
float nodeRadiusGraphSpace = nodeSize * u_correctionRatio / u_sizeRatio * 2.0;
float nodeRadiusNDC = nodeRadiusGraphSpace * matrixScaleX;
float nodeRadiusPixels = nodeRadiusNDC * u_resolution.x / 2.0;
`,Ac=`
mat2 rotate2D(float angle) {
  float c = cos(angle);
  float s = sin(angle);
  return mat2(c, -s, s, c);
}
`,Io=`
vec2 getLabelDirection(float positionMode) {
  if (positionMode < 0.5) return vec2(1.0, 0.0);   // Right
  if (positionMode < 1.5) return vec2(-1.0, 0.0);  // Left
  if (positionMode < 2.5) return vec2(0.0, -1.0);  // Above
  if (positionMode < 3.5) return vec2(0.0, 1.0);   // Below
  return vec2(0.0);                                 // Over (centered)
}
`,wc=`
float sdfBox(vec2 p, vec2 halfSize) {
  vec2 d = abs(p) - halfSize;
  return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0);
}
`,Rc=`
float sdfRotatedBox(vec2 p, vec2 halfSize, float angle) {
  float c = cos(-angle);
  float s = sin(-angle);
  vec2 rotatedP = mat2(c, -s, s, c) * p;
  return sdfBox(rotatedP, halfSize);
}
`,Dc=`
float sdfRoundedBox(vec2 p, vec2 halfSize, float radius) {
  vec2 d = abs(p) - halfSize + radius;
  return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - radius;
}
`,Lc=`
float sdfRoundedRotatedBox(vec2 p, vec2 halfSize, float angle, float radius) {
  float c = cos(-angle);
  float s = sin(-angle);
  vec2 rotatedP = mat2(c, -s, s, c) * p;
  return sdfRoundedBox(rotatedP, halfSize, radius);
}
`,No=`
vec2 labelBoxCenter(float positionMode, float labelStart, vec2 halfSize, float textHalfY) {
  if (positionMode < 0.5) return vec2(labelStart + halfSize.x, 0.0);    // right
  if (positionMode < 1.5) return vec2(-(labelStart + halfSize.x), 0.0); // left
  if (positionMode < 2.5) return vec2(0.0, -(labelStart + textHalfY));  // above
  if (positionMode < 3.5) return vec2(0.0, labelStart + textHalfY);     // below
  return vec2(0.0);                                                     // over
}
`,xr=2,$e=`
vec4 readNodeData(sampler2D nodeDataTexture, int nodeDataTextureWidth, int nodeIndex) {
  int t = nodeIndex * `.concat(xr,`;
  ivec2 coord = ivec2(t % nodeDataTextureWidth, t / nodeDataTextureWidth);
  return texelFetch(nodeDataTexture, coord, 0);
}
`),dt=`
vec4 readNodeFlags(sampler2D nodeDataTexture, int nodeDataTextureWidth, int nodeIndex) {
  int t = nodeIndex * `.concat(xr,` + 1;
  ivec2 coord = ivec2(t % nodeDataTextureWidth, t / nodeDataTextureWidth);
  return texelFetch(nodeDataTexture, coord, 0);
}
`),kc=`
vec4 readNodeColor(sampler2D nodeDataTexture, int nodeDataTextureWidth, int nodeIndex) {
  int t = nodeIndex * `.concat(xr,` + 1;
  ivec2 coord = ivec2(t % nodeDataTextureWidth, t / nodeDataTextureWidth);
  vec4 texel = texelFetch(nodeDataTexture, coord, 0);
  float r = floor(texel.b / 65536.0);
  float g = floor(mod(texel.b, 65536.0) / 256.0);
  float b = mod(texel.b, 256.0);
  return vec4(r / 255.0, g / 255.0, b / 255.0, texel.a);
}
`),Bt=`
vec4 readFrameTexel(sampler2D frameTexture, int frameTextureWidth, int index) {
  ivec2 coord = ivec2(index % frameTextureWidth, index / frameTextureWidth);
  return texelFetch(frameTexture, coord, 0);
}
`;function Cc(n,a){var t=function(o){return sa(o,"uv","size")};if(n.length===1)return{code:xo(t(n[0])),multiShape:!1};var e=n.map(function(i,o){return"    case ".concat(a?a[o]:o,": return ").concat(t(i),";")}).join(`
`),r=`
float queryShapeSDF(int shapeId, vec2 uv, float size) {
  switch (shapeId) {
`.concat(e,`
    default: return `).concat(t(n[0]),`;
  }
}
int g_shapeId;
`).concat(xo("queryShapeSDF(g_shapeId, uv, size)"),`
`);return{code:r,multiShape:!0}}function xo(n){return`
float findEdgeDistance(vec2 direction, float size) {
  float lo = 0.0, hi = 2.0;
  for (int i = 0; i < 8; i++) {
    float mid = (lo + hi) * 0.5;
    vec2 uv = direction * mid;
    if (`.concat(n,` < 0.0) lo = mid; else hi = mid;
  }
  return (lo + hi) * 0.5;
}
`)}function Pc(n,a){for(;!{}.hasOwnProperty.call(n,a)&&(n=ot(n))!==null;);return n}function gr(){return gr=typeof Reflect<"u"&&Reflect.get?Reflect.get.bind():function(n,a,t){var e=Pc(n,a);if(e){var r=Object.getOwnPropertyDescriptor(e,a);return r.get?r.get.call(arguments.length<3?n:t):r.value}},gr.apply(null,arguments)}function pe(n,a,t,e){var r=gr(ot(1&e?n.prototype:n),a,t);return 2&e&&typeof r=="function"?function(i){return r.apply(t,i)}:r}var Fc=1024,Ic=1.5,Mo=-1,la=(function(){function n(a,t){var e=arguments.length>2&&arguments[2]!==void 0?arguments[2]:Fc;J(this,n),A(this,"texture",null),A(this,"dirty",!1),A(this,"dirtyRangeStart",1/0),A(this,"dirtyRangeEnd",-1),A(this,"indexMap",new Map),A(this,"freeIndices",[]),A(this,"nextIndex",0),this.gl=a,this.maxTextureSize=a.getParameter(a.MAX_TEXTURE_SIZE),this.TEXELS_PER_ITEM=t,this.capacity=this.roundUpToPowerOfTwo(e);var r=this.computeTextureDimensions(this.capacity);this.textureWidth=r.width,this.textureHeight=r.height,this.data=new Float32Array(this.textureWidth*this.textureHeight*4),this.createTexture()}return ee(n,[{key:"computeTextureDimensions",value:function(t){var e=t*this.TEXELS_PER_ITEM,r=Math.min(e,this.maxTextureSize),i=Math.ceil(e/r);return{width:r,height:i}}},{key:"roundUpToPowerOfTwo",value:function(t){return Math.pow(2,Math.ceil(Math.log2(Math.max(1,t))))}},{key:"createTexture",value:function(){var t=this.gl;this.texture=t.createTexture(),t.activeTexture(t.TEXTURE0),t.bindTexture(t.TEXTURE_2D,this.texture),t.texImage2D(t.TEXTURE_2D,0,t.RGBA32F,this.textureWidth,this.textureHeight,0,t.RGBA,t.FLOAT,this.data),t.texParameteri(t.TEXTURE_2D,t.TEXTURE_MIN_FILTER,t.NEAREST),t.texParameteri(t.TEXTURE_2D,t.TEXTURE_MAG_FILTER,t.NEAREST),t.texParameteri(t.TEXTURE_2D,t.TEXTURE_WRAP_S,t.CLAMP_TO_EDGE),t.texParameteri(t.TEXTURE_2D,t.TEXTURE_WRAP_T,t.CLAMP_TO_EDGE),t.bindTexture(t.TEXTURE_2D,null)}},{key:"resize",value:function(t){if(!(t<=this.capacity)){var e=this.roundUpToPowerOfTwo(Math.ceil(t*Ic)),r=this.gl,i=this.computeTextureDimensions(e),o=new Float32Array(i.width*i.height*4);o.set(this.data),this.texture&&r.deleteTexture(this.texture),this.data=o,this.capacity=e,this.textureWidth=i.width,this.textureHeight=i.height,this.createTexture(),this.dirty=!0,this.dirtyRangeStart=0,this.dirtyRangeEnd=this.nextIndex}}},{key:"allocate",value:function(t){var e=this.indexMap.get(t);if(e!==void 0)return e;var r;return this.freeIndices.length>0?r=this.freeIndices.pop():(r=this.nextIndex++,r>=this.capacity&&this.resize(r+1)),this.indexMap.set(t,r),r}},{key:"free",value:function(t){var e=this.indexMap.get(t);if(e!==void 0){this.indexMap.delete(t),this.freeIndices.push(e);for(var r=e*this.TEXELS_PER_ITEM*4,i=0;i<this.TEXELS_PER_ITEM*4;i++)this.data[r+i]=0;this.markDirty(e)}}},{key:"getIndex",value:function(t){var e;return(e=this.indexMap.get(t))!==null&&e!==void 0?e:-1}},{key:"has",value:function(t){return this.indexMap.has(t)}},{key:"markDirty",value:function(t){this.dirty=!0,this.dirtyRangeStart=Math.min(this.dirtyRangeStart,t),this.dirtyRangeEnd=Math.max(this.dirtyRangeEnd,t+1)}},{key:"upload",value:function(){if(!(!this.dirty||!this.texture)){var t=this.gl,e=this.textureWidth;t.activeTexture(t.TEXTURE0),t.bindTexture(t.TEXTURE_2D,this.texture);var r=this.dirtyRangeStart*this.TEXELS_PER_ITEM,i=Math.min(this.dirtyRangeEnd*this.TEXELS_PER_ITEM,this.capacity*this.TEXELS_PER_ITEM);if(r<i)for(var o=Math.floor(r/e),s=Math.floor((i-1)/e),l=o;l<=s;l++){var u=l*e,d=Math.min(u+e,this.capacity*this.TEXELS_PER_ITEM),c=Math.max(r,u),h=Math.min(i,d);if(c<h){var f=c-u,g=h-c,m=this.data.subarray(c*4,h*4);t.texSubImage2D(t.TEXTURE_2D,0,f,l,g,1,t.RGBA,t.FLOAT,m)}}t.bindTexture(t.TEXTURE_2D,null),this.dirty=!1,this.dirtyRangeStart=1/0,this.dirtyRangeEnd=-1}}},{key:"bind",value:function(t){var e=this.gl;e.activeTexture(e.TEXTURE0+t),e.bindTexture(e.TEXTURE_2D,this.texture)}},{key:"getTexture",value:function(){return this.texture}},{key:"getCapacity",value:function(){return this.capacity}},{key:"getTextureWidth",value:function(){return this.textureWidth}},{key:"getTextureHeight",value:function(){return this.textureHeight}},{key:"getTexelsPerItem",value:function(){return this.TEXELS_PER_ITEM}},{key:"getCount",value:function(){return this.indexMap.size}},{key:"getHighWaterMark",value:function(){return this.nextIndex}},{key:"isDirty",value:function(){return this.dirty}},{key:"clear",value:function(){this.indexMap.clear(),this.freeIndices=[],this.nextIndex=0,this.data.fill(0),this.dirty=!0,this.dirtyRangeStart=0,this.dirtyRangeEnd=this.capacity}},{key:"restore",value:function(){this.createTexture(),this.dirty=!1,this.dirtyRangeStart=1/0,this.dirtyRangeEnd=-1}},{key:"kill",value:function(){this.texture&&(this.gl.deleteTexture(this.texture),this.texture=null),this.indexMap.clear(),this.freeIndices=[]}}])})();function ke(n){var a={},t={},e=0,r=z(n),i;try{for(r.s();!(i=r.n()).done;){var o=i.value,s=z(o.attributes),l;try{for(s.s();!(l=s.n()).done;){var u=l.value,d=u.name.replace(/^a_/,"");d in a||(a[d]=e,t[d]=u,e+=u.size)}}catch(c){s.e(c)}finally{s.f()}}}catch(c){r.e(c)}finally{r.f()}return{floatsPerItem:e,texelsPerItem:Math.max(1,Math.ceil(e/4)),offsets:a,specs:t}}var ua=(function(n){function a(t,e,r){var i;return J(this,a),i=le(this,a,[t,e.texelsPerItem,r]),i.floatsPerItem=e.floatsPerItem,i}return ue(a,n),ee(a,[{key:"updateAllAttributes",value:function(e,r){var i=this.indexMap.get(e);i===void 0&&(i=this.allocate(e));for(var o=i*this.TEXELS_PER_ITEM*4,s=Math.min(r.length,this.floatsPerItem),l=0;l<s;l++)this.data[o+l]=r[l];this.markDirty(i)}},{key:"updateAllAttributesAtRow",value:function(e,r){e>=this.capacity&&this.resize(e+1);for(var i=e*this.TEXELS_PER_ITEM*4,o=Math.min(r.length,this.floatsPerItem),s=0;s<o;s++)this.data[i+s]=r[s];this.markDirty(e)}}])})(la);function da(n,a,t){for(var e=[],r=new Set,i=0;i<n.length;i++){var o=n[i],s=z(o.attributes),l;try{for(s.s();!(l=s.n()).done;){var u=l.value,d=u.name.replace(/^a_/,"");if(!r.has(d)){r.add(d);var c=a.offsets[d];if(c!==void 0){var h=t?.get(i);e.push({sourceKey:u.source||d,packedOffset:c,size:u.size,isColor:u.size===4&&!!u.normalized,defaultNum:typeof u.defaultValue=="number"?u.defaultValue:u.defaultValue===!0?1:0,defaultColor:typeof u.defaultValue=="string"?u.defaultValue:"",sourceIndex:i,hasLifecycleHook:!!(h!=null&&h.getAttributeData)})}}}}catch(f){s.e(f)}finally{s.f()}}return e}function ca(n,a,t,e,r,i){t.fill(0);for(var o=0,s=n.length;o<s;o++){var l=n[o],u=l.packedOffset,d=void 0;if(l.hasLifecycleHook){var c=r.get(l.sourceIndex-i);d=c.getAttributeData(a,l.sourceKey),d===null&&(d=a[l.sourceKey])}else d=a[l.sourceKey];if(l.isColor){var h=typeof d=="string"?d:l.defaultColor||e,f=Je(h),g=re(f,4),m=g[0],v=g[1],p=g[2],b=g[3];t[u]=m/255,t[u+1]=v/255,t[u+2]=p/255,t[u+3]=b/255}else if(l.size===1)t[u]=typeof d=="number"?d:typeof d=="boolean"?d?1:0:l.defaultNum;else{var y=Array.isArray(d)?d:null;if(y)for(var _=0;_<l.size;_++){var x;t[u+_]=(x=y[_])!==null&&x!==void 0?x:0}}}}var ta=["r","g","b","a"];function Mt(n,a){var t=n.offsets,e=n.specs,r=n.texelsPerItem,i=n.floatsPerItem,o=Object.keys(t);if(o.length===0||i===0)return{fetchCode:"",varyingAssignments:""};var s=a.varPrefix,l=a.baseTexelExpr,u=a.textureWidthUniform,d=a.textureSamplerUniform,c=a.outputPrefix,h=c===void 0?"v_":c,f=[];f.push("  int ".concat(s,"BaseTexel = ").concat(l,";")),f.push("");for(var g=0;g<r;g++)f.push("  ivec2 ".concat(s,"Coord").concat(g," = ivec2((").concat(s,"BaseTexel + ").concat(g,") % ").concat(u,", (").concat(s,"BaseTexel + ").concat(g,") / ").concat(u,");")),f.push("  vec4 ".concat(s,"Texel").concat(g," = texelFetch(").concat(d,", ").concat(s,"Coord").concat(g,", 0);"));f.push("");for(var m=[],v=function(){var _=b[p],x=e[_],T=t[_],w=Math.floor(T/4),S=T%4,D="".concat(s,"Texel").concat(w),k="".concat(s,"Texel").concat(w+1),R="".concat(s,"Fetched_").concat(_);if(x.size===1)f.push("  float ".concat(R," = ").concat(D,".").concat(ta[S],";"));else if(x.size===4&&S===0)f.push("  vec4 ".concat(R," = ").concat(D,";"));else{var E=S+x.size;if(E<=4){var C="vec".concat(x.size),L=ta.slice(S,E).join("");f.push("  ".concat(C," ").concat(R," = ").concat(D,".").concat(L,";"))}else{var I=x.size===4?"vec4":"vec".concat(x.size),M=ta.slice(S).map(function(P){return"".concat(D,".").concat(P)}),N=ta.slice(0,E-4).map(function(P){return"".concat(k,".").concat(P)}),F=[].concat(q(M),q(N)).join(", ");f.push("  ".concat(I," ").concat(R," = ").concat(I,"(").concat(F,");"))}}m.push("  ".concat(h).concat(_," = ").concat(R,";"))},p=0,b=o;p<b.length;p++)v();return{fetchCode:f.join(`
`),varyingAssignments:m.join(`
`)}}function _r(n,a,t){if(!(!a||t.type==="sampler2D"))switch(t.type){case"float":n.uniform1f(a,t.value);break;case"int":case"bool":n.uniform1i(a,t.value);break;case"vec2":n.uniform2fv(a,t.value);break;case"vec3":n.uniform3fv(a,t.value);break;case"vec4":n.uniform4fv(a,t.value);break;case"mat3":n.uniformMatrix3fv(a,!1,t.value);break;case"mat4":n.uniformMatrix4fv(a,!1,t.value);break}}var Nc=A(A(A(A(A(A(A(A({},WebGL2RenderingContext.BOOL,1),WebGL2RenderingContext.BYTE,1),WebGL2RenderingContext.UNSIGNED_BYTE,1),WebGL2RenderingContext.SHORT,2),WebGL2RenderingContext.UNSIGNED_SHORT,2),WebGL2RenderingContext.INT,4),WebGL2RenderingContext.UNSIGNED_INT,4),WebGL2RenderingContext.FLOAT,4);function na(n){var a=n.match(/^(#version[^\n]*\n)/);return a?a[1]+`#define PICKING_MODE
`+n.slice(a[1].length):`#define PICKING_MODE
`+n}var ct=(function(){function n(a,t,e){J(this,n),A(this,"floats",new Float32Array),A(this,"ints",new Uint32Array),A(this,"constantArray",new Float32Array),A(this,"capacity",0),A(this,"verticesCount",0),A(this,"bufferGeneration",0),A(this,"uploadedGeneration",new Map),A(this,"constantBufferGeneration",0),A(this,"uploadedConstantGeneration",new Map),A(this,"renderOffset",0),A(this,"renderCount",-1),A(this,"debugStats",{drawCalls:0,verticesDrawn:0,bufferUploadBytes:0}),A(this,"shadersLogged",!1),A(this,"pickProgram",null);var r=this.getDefinition();if(this.VERTICES=r.VERTICES,this.VERTEX_SHADER_SOURCE=r.VERTEX_SHADER_SOURCE,this.FRAGMENT_SHADER_SOURCE=r.FRAGMENT_SHADER_SOURCE,this.UNIFORMS=r.UNIFORMS,this.ATTRIBUTES=r.ATTRIBUTES,this.METHOD=r.METHOD,this.CONSTANT_ATTRIBUTES="CONSTANT_ATTRIBUTES"in r?r.CONSTANT_ATTRIBUTES:[],this.CONSTANT_DATA="CONSTANT_DATA"in r?r.CONSTANT_DATA:[],this.isInstanced="CONSTANT_ATTRIBUTES"in r,this.ATTRIBUTES_ITEMS_COUNT=fr(this.ATTRIBUTES),this.STRIDE=this.VERTICES*this.ATTRIBUTES_ITEMS_COUNT,this.renderer=e,this.normalProgram=this.getProgramInfo("normal",a,r.VERTEX_SHADER_SOURCE,r.FRAGMENT_SHADER_SOURCE,null),this.pickProgram=this.getProgramInfo("pick",a,na(r.VERTEX_SHADER_SOURCE),na(r.FRAGMENT_SHADER_SOURCE),null),this.isInstanced){var i=fr(this.CONSTANT_ATTRIBUTES);if(this.CONSTANT_DATA.length!==this.VERTICES)throw new Error("Program: error while getting constant data (expected ".concat(this.VERTICES," items, received ").concat(this.CONSTANT_DATA.length," instead)"));this.constantArray=new Float32Array(this.CONSTANT_DATA.length*i);for(var o=0;o<this.CONSTANT_DATA.length;o++){var s=this.CONSTANT_DATA[o];if(s.length!==i)throw new Error("Program: error while getting constant data (one vector has ".concat(s.length," items instead of ").concat(i,")"));for(var l=0;l<s.length;l++)this.constantArray[o*i+l]=s[l]}this.STRIDE=this.ATTRIBUTES_ITEMS_COUNT}}return ee(n,[{key:"kill",value:function(){yo(this.normalProgram),this.pickProgram&&yo(this.pickProgram)}},{key:"resetDebugStats",value:function(){this.debugStats.drawCalls=0,this.debugStats.verticesDrawn=0,this.debugStats.bufferUploadBytes=0}},{key:"getProgramInfo",value:function(t,e,r,i,o){var s=e.createBuffer();if(s===null)throw new Error("Program: error while creating the WebGL buffer.");var l=pr(e,r),u=vr(e,i),d=mr(e,[l,u]),c={};this.UNIFORMS.forEach(function(g){var m=e.getUniformLocation(d,g);m&&(c[g]=m)});var h={};this.ATTRIBUTES.forEach(function(g){h[g.name]=e.getAttribLocation(d,g.name)});var f;if(this.isInstanced&&(this.CONSTANT_ATTRIBUTES.forEach(function(g){h[g.name]=e.getAttribLocation(d,g.name)}),f=e.createBuffer(),f===null))throw new Error("Program: error while creating the WebGL constant buffer.");return{name:t,program:d,gl:e,frameBuffer:o,buffer:s,constantBuffer:f||{},uniformLocations:c,attributeLocations:h,isPicking:t==="pick",vertexShader:l,fragmentShader:u}}},{key:"bindProgram",value:function(t){var e=this,r=0,i=t.gl,o=t.buffer;if(this.isInstanced){if(i.bindBuffer(i.ARRAY_BUFFER,t.constantBuffer),r=0,this.CONSTANT_ATTRIBUTES.forEach(function(d){return r+=e.bindAttribute(d,t,r,!1)}),this.uploadedConstantGeneration.get(t.constantBuffer)!==this.constantBufferGeneration){var l;i.bufferData(i.ARRAY_BUFFER,this.constantArray,i.STATIC_DRAW),this.uploadedConstantGeneration.set(t.constantBuffer,this.constantBufferGeneration),(l=this.renderer)!==null&&l!==void 0&&l.getSetting("DEBUG_logRenderStats")&&(this.debugStats.bufferUploadBytes+=this.constantArray.byteLength)}if(i.bindBuffer(i.ARRAY_BUFFER,t.buffer),r=this.renderOffset*this.ATTRIBUTES_ITEMS_COUNT*Float32Array.BYTES_PER_ELEMENT,this.ATTRIBUTES.forEach(function(d){return r+=e.bindAttribute(d,t,r,!0)}),this.uploadedGeneration.get(o)!==this.bufferGeneration){var u;i.bufferData(i.ARRAY_BUFFER,this.floats,i.DYNAMIC_DRAW),this.uploadedGeneration.set(o,this.bufferGeneration),(u=this.renderer)!==null&&u!==void 0&&u.getSetting("DEBUG_logRenderStats")&&(this.debugStats.bufferUploadBytes+=this.floats.byteLength)}}else if(i.bindBuffer(i.ARRAY_BUFFER,o),r=0,this.ATTRIBUTES.forEach(function(d){return r+=e.bindAttribute(d,t,r)}),this.uploadedGeneration.get(o)!==this.bufferGeneration){var s;i.bufferData(i.ARRAY_BUFFER,this.floats,i.DYNAMIC_DRAW),this.uploadedGeneration.set(o,this.bufferGeneration),(s=this.renderer)!==null&&s!==void 0&&s.getSetting("DEBUG_logRenderStats")&&(this.debugStats.bufferUploadBytes+=this.floats.byteLength)}i.bindBuffer(i.ARRAY_BUFFER,null)}},{key:"unbindProgram",value:function(t){var e=this;this.isInstanced?(this.CONSTANT_ATTRIBUTES.forEach(function(r){return e.unbindAttribute(r,t,!1)}),this.ATTRIBUTES.forEach(function(r){return e.unbindAttribute(r,t,!0)})):this.ATTRIBUTES.forEach(function(r){return e.unbindAttribute(r,t)})}},{key:"bindAttribute",value:function(t,e,r,i){var o=Nc[t.type];if(typeof o!="number")throw new Error('Program.bind: yet unsupported attribute type "'.concat(t.type,'"'));var s=e.attributeLocations[t.name],l=e.gl;if(s!==-1){l.enableVertexAttribArray(s);var u=this.isInstanced?(i?this.ATTRIBUTES_ITEMS_COUNT:fr(this.CONSTANT_ATTRIBUTES))*Float32Array.BYTES_PER_ELEMENT:this.ATTRIBUTES_ITEMS_COUNT*Float32Array.BYTES_PER_ELEMENT;l.vertexAttribPointer(s,t.size,t.type,t.normalized||!1,u,r),this.isInstanced&&i&&l.vertexAttribDivisor(s,1)}return t.size*o}},{key:"unbindAttribute",value:function(t,e,r){var i=e.attributeLocations[t.name],o=e.gl;i!==-1&&(o.disableVertexAttribArray(i),this.isInstanced&&r&&o.vertexAttribDivisor(i,0))}},{key:"reallocate",value:function(t){t!==this.capacity&&(this.capacity=t,this.verticesCount=this.VERTICES*t,this.floats=new Float32Array(this.isInstanced?this.capacity*this.ATTRIBUTES_ITEMS_COUNT:this.verticesCount*this.ATTRIBUTES_ITEMS_COUNT),this.ints=new Uint32Array(this.floats.buffer),this.invalidateBuffers())}},{key:"invalidateBuffers",value:function(){this.bufferGeneration++,this.constantBufferGeneration++}},{key:"hasNothingToRender",value:function(){return this.verticesCount===0}},{key:"setTypedUniform",value:function(t,e){var r;_r(e.gl,(r=e.uniformLocations[t.name])!==null&&r!==void 0?r:null,t)}},{key:"renderProgram",value:function(t,e){var r=e.gl,i=e.program,o=e.isPicking;o?r.disable(r.BLEND):r.enable(r.BLEND),r.useProgram(i),this.setUniforms(t,e),this.drawWebGL(this.METHOD,e)}},{key:"render",value:function(t,e,r){var i;if(!this.shadersLogged&&(i=this.renderer)!==null&&i!==void 0&&i.getSetting("DEBUG_logShaders")&&(this.shadersLogged=!0,console.log("[sigma] DEBUG_logShaders: ".concat(this.constructor.name),{normal:{vertexShaderSource:this.VERTEX_SHADER_SOURCE,fragmentShaderSource:this.FRAGMENT_SHADER_SOURCE},pick:{vertexShaderSource:na(this.VERTEX_SHADER_SOURCE),fragmentShaderSource:na(this.FRAGMENT_SHADER_SOURCE)}})),!this.hasNothingToRender()){this.renderOffset=e??0,this.renderCount=r??-1;var o=this.normalProgram.gl;if(o.bindFramebuffer(o.FRAMEBUFFER,null),o.viewport(0,0,t.width*t.pixelRatio,t.height*t.pixelRatio),this.bindProgram(this.normalProgram),this.renderProgram(t,this.normalProgram),this.unbindProgram(this.normalProgram),this.pickProgram&&t.pickingFrameBuffer){var s=Math.ceil(t.width*t.pixelRatio/t.downSizingRatio),l=Math.ceil(t.height*t.pixelRatio/t.downSizingRatio);o.bindFramebuffer(o.FRAMEBUFFER,t.pickingFrameBuffer),o.viewport(0,0,s,l),this.bindProgram(this.pickProgram),this.renderProgram(t,this.pickProgram),this.unbindProgram(this.pickProgram),o.bindFramebuffer(o.FRAMEBUFFER,null),o.viewport(0,0,t.width*t.pixelRatio,t.height*t.pixelRatio)}}}},{key:"drawWebGL",value:function(t,e){var r,i=e.gl,o=this.renderCount>=0?this.renderCount:this.capacity;(r=this.renderer)!==null&&r!==void 0&&r.getSetting("DEBUG_logRenderStats")&&(this.debugStats.drawCalls++,this.debugStats.verticesDrawn+=o*this.VERTICES),this.isInstanced?i.drawArraysInstanced(t,0,this.VERTICES,o):i.drawArrays(t,this.renderOffset*this.VERTICES,o*this.VERTICES)}}])})(),at=2,gn=7,Go={below:0,above:1,left:2,right:3};function Mc(){var n=`#version 300 es
precision highp float;

uniform mat3 u_matrix;
uniform vec2 u_resolution;
uniform float u_labelPixelSnapping;
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_cameraAngle;
uniform float u_pixelRatio;
uniform float u_labelMargin;
uniform float u_zoomLabelSizeRatio;

uniform sampler2D u_nodeDataTexture;
uniform int u_nodeDataTextureWidth;
uniform sampler2D u_nodeFrameTexture;
uniform int u_nodeFrameTextureWidth;

// Atlas size is fixed at 2048\xD72048 \u2014 matches AttachmentManager.ATLAS_SIZE.
uniform sampler2D u_atlasTexture;
const vec2 u_atlasSize = vec2(2048.0);

// Per-instance
in float a_nodeIndex;           // node-data texture index
in vec4 a_atlasRect;            // x, y, width, height in atlas pixels
in vec2 a_attachmentSize;       // attachment dimensions (CSS px)
in float a_positionMode;        // label position: 0=right 1=left 2=above 3=below 4=over
in float a_attachmentPlacement; // 0=below 1=above 2=left 3=right (relative to label)
in float a_labelWidth;          // label width (CSS px)
in float a_labelHeight;         // label height: font line box (CSS px)
in float a_textHeight;          // actual glyph height (CSS px)
in float a_labelAngle;          // label rotation angle (radians)

// Per-vertex (constant)
in vec2 a_quadCorner;           // [-1,-1], [1,-1], [-1,1], [1,1]

out vec2 v_texCoord;

`.concat($e,`
`).concat(dt,`
`).concat(Bt,`
`).concat(No,`
`).concat(Ac,`

void main() {
  int nodeIdx = int(a_nodeIndex);

  // Node data: (x, y, size, shapeId).
  vec4 nodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx);
  vec2 nodePos = nodeData.xy;
  float nodeSize = nodeData.z;

  // Normalized edge distance from the shared frame texture (the frame-pass ran
  // the SDF search once; we just read the result).
  float edgeDist = readFrameTexel(u_nodeFrameTexture, u_nodeFrameTextureWidth, nodeIdx).r;

  // Per-node label rotation alignment: 0 = viewport, 1 = label turns with camera.
  float labelRotation = readNodeFlags(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx).g;

  vec3 nodeClip = u_matrix * vec3(nodePos, 1.0);

  // Node radius in physical pixels (matches label/background).
  float matrixScaleX = length(vec2(u_matrix[0][0], u_matrix[1][0]));
  float nodeRadiusGraphSpace = nodeSize * u_correctionRatio / u_sizeRatio * 2.0;
  float nodeRadiusPixels = nodeRadiusGraphSpace * matrixScaleX * u_resolution.x / 2.0;

  // CSS-px inputs -> physical px, scaled by the zoom-dependent label ratio, so
  // the attachment stays glued to the label box exactly as the label scales.
  float zoomScale = u_zoomLabelSizeRatio;
  vec2 labelHalf = vec2(a_labelWidth, a_labelHeight) * 0.5 * zoomScale * u_pixelRatio;
  vec2 attachHalf = a_attachmentSize * 0.5 * zoomScale * u_pixelRatio;
  float gap = `).concat(at.toFixed(1),` * zoomScale * u_pixelRatio;
  float labelMargin = u_labelMargin * zoomScale * u_pixelRatio;

  // Graph-aligned labels add the camera angle so the attachment orbits with the box.
  mat2 labelRotMat = rotate2D(a_labelAngle - labelRotation * u_cameraAngle);

  // Label box center relative to the node center (pre-rotation). The shape-aware
  // edge distance comes from the frame texture, so placement matches the label.
  vec2 boxCenter = vec2(0.0);
  if (a_positionMode < 4.0) {
    float labelStart = nodeRadiusPixels * edgeDist + labelMargin;
    float textHalf = a_textHeight * 0.5 * zoomScale * u_pixelRatio;
    boxCenter = labelBoxCenter(a_positionMode, labelStart, labelHalf, textHalf);
  }

  // Horizontal anchor of below/above attachments tracks the label position, so
  // the attachment hangs from the label edge nearest the node (or is centered
  // when the label itself is node-centered): right->left, left->right, else center.
  float anchorX = 0.0;
  if (a_positionMode < 0.5) anchorX = -labelHalf.x + attachHalf.x;       // right label
  else if (a_positionMode < 1.5) anchorX = labelHalf.x - attachHalf.x;   // left label

  // Attachment center relative to the box (pre-rotation, Y-down). This offset
  // depends only on the box, the gap and the attachment size \u2014 never the shape.
  vec2 attachCenter;
  if (a_attachmentPlacement < 0.5) {
    // below
    attachCenter = boxCenter + vec2(anchorX, labelHalf.y + gap + attachHalf.y);
  } else if (a_attachmentPlacement < 1.5) {
    // above
    attachCenter = boxCenter + vec2(anchorX, -(labelHalf.y + gap + attachHalf.y));
  } else if (a_attachmentPlacement < 2.5) {
    // left, top-aligned
    attachCenter = boxCenter + vec2(-(labelHalf.x + gap + attachHalf.x), -labelHalf.y + attachHalf.y);
  } else {
    // right, top-aligned
    attachCenter = boxCenter + vec2(labelHalf.x + gap + attachHalf.x, -labelHalf.y + attachHalf.y);
  }

  // Rotate the whole assembly by the label angle, around the node center.
  vec2 rotatedCenter = labelRotMat * attachCenter;
  vec2 cornerOffset = labelRotMat * (a_quadCorner * attachHalf);

  // Node center in screen px (Y-down).
  vec2 nodeScreen = vec2(
    (nodeClip.x + 1.0) * u_resolution.x,
    (1.0 - nodeClip.y) * u_resolution.y
  ) * 0.5;

  // Snap node center to the pixel grid so label/backdrop/attachment move as one.
  vec2 snapDelta = (round(nodeScreen) - nodeScreen) * u_labelPixelSnapping;

  // Snap the quad's top-left to integer pixels so atlas texels map 1:1.
  vec2 centerScreen = nodeScreen + rotatedCenter + snapDelta;
  vec2 topLeft = centerScreen - attachHalf;
  topLeft = mix(topLeft, round(topLeft), u_labelPixelSnapping);
  centerScreen = topLeft + attachHalf;

  vec2 vertexScreen = centerScreen + cornerOffset;
  gl_Position = vec4(
    vertexScreen.x * 2.0 / u_resolution.x - 1.0,
    1.0 - vertexScreen.y * 2.0 / u_resolution.y,
    0.0, 1.0
  );

  vec2 texOrigin = a_atlasRect.xy / u_atlasSize;
  vec2 texSize = a_atlasRect.zw / u_atlasSize;
  vec2 uv = (a_quadCorner + 1.0) / 2.0;
  v_texCoord = texOrigin + uv * texSize;
}
`);return n}var Gc=`#version 300 es
precision highp float;

uniform sampler2D u_atlasTexture;

in vec2 v_texCoord;

layout(location = 0) out vec4 fragColor;
#ifdef PICKING_MODE
layout(location = 1) out vec4 pickColor;
#endif

void main() {
  // Canvas textures are premultiplied; output directly for (ONE, 1-SRC_ALPHA) blending
  vec4 color = texture(u_atlasTexture, v_texCoord);
  if (color.a < 0.01) discard;
  fragColor = color;
#ifdef PICKING_MODE
  pickColor = vec4(0.0); // Attachments are not pickable
#endif
}
`;function zc(n,a,t,e){var r,i,o=e.label,s=o===void 0?{}:o,l=(r=s.margin)!==null&&r!==void 0?r:zt,u=(i=s.zoomToLabelSizeRatioFunction)!==null&&i!==void 0?i:function(){return 1},d=Mc(),c=Gc,h=(function(f){function g(){var m;J(this,g);for(var v=arguments.length,p=new Array(v),b=0;b<v;b++)p[b]=arguments[b];return m=le(this,g,[].concat(p)),A(m,"totalCount",0),A(m,"bufferCapacity",0),m}return ue(g,f),ee(g,[{key:"getDefinition",value:function(){var v=WebGL2RenderingContext,p=v.FLOAT,b=v.TRIANGLE_STRIP;return{VERTICES:4,VERTEX_SHADER_SOURCE:d,FRAGMENT_SHADER_SOURCE:c,METHOD:b,UNIFORMS:["u_matrix","u_resolution","u_labelPixelSnapping","u_sizeRatio","u_correctionRatio","u_cameraAngle","u_pixelRatio","u_labelMargin","u_zoomLabelSizeRatio","u_nodeDataTexture","u_nodeDataTextureWidth","u_nodeFrameTexture","u_nodeFrameTextureWidth","u_atlasTexture"],ATTRIBUTES:[{name:"a_nodeIndex",size:1,type:p},{name:"a_atlasRect",size:4,type:p},{name:"a_attachmentSize",size:2,type:p},{name:"a_positionMode",size:1,type:p},{name:"a_attachmentPlacement",size:1,type:p},{name:"a_labelWidth",size:1,type:p},{name:"a_labelHeight",size:1,type:p},{name:"a_textHeight",size:1,type:p},{name:"a_labelAngle",size:1,type:p}],CONSTANT_ATTRIBUTES:[{name:"a_quadCorner",size:2,type:p}],CONSTANT_DATA:[[-1,-1],[1,-1],[-1,1],[1,1]]}}},{key:"processAttachment",value:function(v,p){var b=this.floats,y=v*this.STRIDE;b[y++]=p.nodeIndex,b[y++]=p.atlasX,b[y++]=p.atlasY,b[y++]=p.atlasW,b[y++]=p.atlasH,b[y++]=p.attachWidth,b[y++]=p.attachHeight,b[y++]=p.positionMode,b[y++]=p.attachmentPlacement,b[y++]=p.labelWidth,b[y++]=p.labelHeight,b[y++]=p.textHeight,b[y++]=p.labelAngle}},{key:"setUniforms",value:function(v,p){var b=p.gl,y=p.uniformLocations;b.uniformMatrix3fv(y.u_matrix,!1,v.matrix),b.uniform2f(y.u_resolution,v.width*v.pixelRatio,v.height*v.pixelRatio),b.uniform1f(y.u_labelPixelSnapping,v.labelPixelSnapping),b.uniform1f(y.u_sizeRatio,v.sizeRatio),b.uniform1f(y.u_correctionRatio,v.correctionRatio),b.uniform1f(y.u_cameraAngle,v.cameraAngle),b.uniform1f(y.u_pixelRatio,v.pixelRatio),b.uniform1f(y.u_labelMargin,g.labelMargin),b.uniform1f(y.u_zoomLabelSizeRatio,1/u(v.zoomRatio)),b.uniform1i(y.u_nodeDataTexture,v.nodeDataTextureUnit),b.uniform1i(y.u_nodeDataTextureWidth,v.nodeDataTextureWidth),b.uniform1i(y.u_nodeFrameTexture,v.nodeFrameTextureUnit),b.uniform1i(y.u_nodeFrameTextureWidth,v.nodeFrameTextureWidth),b.uniform1i(y.u_atlasTexture,gn)}},{key:"reallocateAttachments",value:function(v){this.totalCount=v,v>this.bufferCapacity&&(this.bufferCapacity=Math.max(v,Math.ceil(this.bufferCapacity*1.5)||10),pe(g,"reallocate",this,3)([this.bufferCapacity]))}},{key:"hasNothingToRender",value:function(){return this.totalCount===0}},{key:"drawWebGL",value:function(v,p){var b=p.gl;this.totalCount!==0&&b.drawArraysInstanced(v,0,this.VERTICES,this.totalCount)}}])})(ct);return A(h,"labelMargin",l),new h(n,a,t)}var tt=5;function ha(n,a){return[].concat(q(a),q(n.map(function(t){var e;return{attributes:(e=t.attributes)!==null&&e!==void 0?e:[]}})))}function Ut(n,a){var t=ke(ha(n,a)),e=new Set(n.flatMap(function(u){var d;return(d=u.attributes)!==null&&d!==void 0?d:[]}).map(function(u){return u.name.replace(/^a_/,"")})),r={},i={},o=z(e),s;try{for(o.s();!(s=o.n()).done;){var l=s.value;r[l]=t.offsets[l],i[l]=t.specs[l]}}catch(u){o.e(u)}finally{o.f()}return U(U({},t),{},{offsets:r,specs:i})}function Bc(n,a){var t=new Set(["u_matrix","u_sizeRatio","u_correctionRatio","u_cameraAngle","u_pickingPadding","u_nodeDataTexture","u_layerAttributeTexture"]),e=new Set,r=n.flatMap(function(f){return f.uniforms}).filter(function(f){return t.has(f.name)||e.has(f.name)?!1:(e.add(f.name),!0)}).map(function(f){return"uniform ".concat(f.type," ").concat(f.name,";")}).join(`
`),i=a.flatMap(function(f){return f.uniforms}).filter(function(f){return t.has(f.name)||e.has(f.name)?!1:(e.add(f.name),!0)}).map(function(f){return"uniform ".concat(f.type," ").concat(f.name,";")}).join(`
`),o=ha(n,a),s=new Set,l=o.flatMap(function(f){return f.attributes}).filter(function(f){var g=f.name.replace(/^a_/,"");return s.has(g)?!1:(s.add(g),!0)}).map(function(f){var g=f.name.replace(/^a_/,""),m=f.size===1?"float":"vec".concat(f.size);return"out ".concat(m," v_").concat(g,";")}).join(`
`),u=Mt(ke(o),{varPrefix:"layer",baseTexelExpr:"nodeIdx * u_layerAttributeTexelsPerNode",textureWidthUniform:"u_layerAttributeTextureWidth",textureSamplerUniform:"u_layerAttributeTexture"}),d=u.fetchCode,c=u.varyingAssignments,h=`#version 300 es

// Standard node attributes (per instance) - minimal buffer usage
in float a_nodeIndex;  // Index into node data texture AND layer attribute texture
in vec4 a_id;          // Node ID for picking
in float a_opacity;    // Node opacity, applied once to the final fragment

// Constant attributes (per vertex, same for all instances)
in vec2 a_quadCorner;  // (-1,-1), (1,-1), (1,1), (-1,1) for quad corners

// Standard uniforms
uniform mat3 u_matrix;
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_cameraAngle;
#ifdef PICKING_MODE
uniform float u_pickingPadding;
#endif
uniform sampler2D u_nodeDataTexture;
uniform int u_nodeDataTextureWidth;

// Layer attribute texture uniforms
uniform sampler2D u_layerAttributeTexture;
uniform int u_layerAttributeTextureWidth;
uniform int u_layerAttributeTexelsPerNode;

`.concat(r,`
`).concat(i,`

// Standard varyings
out vec2 v_uv;                    // Normalized coordinates [-1, 1]
out vec4 v_id;
out float v_opacity;
out float v_antialiasingWidth;    // Width for antialiasing in UV space
out float v_pixelSize;            // Node size in pixels (for pixel-mode borders)
out float v_pixelToUV;            // Conversion factor: multiply by this to convert screen pixels to UV units
out float v_shapeId;              // Shape ID for multi-shape programs

// Layer varyings
`).concat(l,`

// Node-data fetch helpers (geometry texel + rotation-flags texel)
`).concat($e,`
`).concat(dt,`

void main() {
  // Fetch node geometry: vec4(x, y, size, shapeId).
  int nodeIdx = int(a_nodeIndex);

  // Hidden nodes are flagged with a negative row by NodeProgram.process(). Push
  // the whole quad outside the clip volume: every vertex lands at the same
  // out-of-range position, so the primitive is fully clipped and rasterizes
  // nothing \u2014 neither to the frame buffer nor to the picking buffer.
  if (nodeIdx < 0) {
    gl_Position = vec4(2.0, 0.0, 0.0, 1.0);
    v_id = vec4(0.0);
    return;
  }

  vec4 nodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx);
  vec2 a_position = nodeData.xy;
  float a_size = nodeData.z;
  v_shapeId = nodeData.w;  // Pass shape ID to fragment shader

  // Per-node rotation alignment: 0 = viewport (screen-upright), 1 = graph.
  float nodeRotation = readNodeFlags(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx).r;

`).concat(d,`

  // Calculate the actual size in pixels
  float size = a_size * u_correctionRatio / u_sizeRatio * 2.0;

  // In PICKING_MODE, inflate the quad by nodePickingPadding pixels on each side
  #ifdef PICKING_MODE
    float paddedSize = size + u_pickingPadding * u_correctionRatio;
    vec2 offset = a_quadCorner * paddedSize;
  #else
    vec2 offset = a_quadCorner * size;
  #endif
  // Counter-rotate the quad offset so viewport-aligned nodes stay upright as the
  // camera turns. Graph-aligned nodes (nodeRotation=1) skip it and turn with the
  // camera. The angle scales by (1 - nodeRotation) so both fall out of one path.
  {
    float ca = u_cameraAngle * (1.0 - nodeRotation);
    float c = cos(ca);
    float s = sin(ca);
    offset = mat2(c, s, -s, c) * offset;
  }
  vec2 position = a_position + offset;

  gl_Position = vec4(
    (u_matrix * vec3(position, 1)).xy,
    0,
    1
  );

  // In PICKING_MODE, UV is scaled beyond [-1, 1] to match the inflated quad
  #ifdef PICKING_MODE
    v_uv = a_quadCorner * (paddedSize / size);
  #else
    v_uv = a_quadCorner;
  #endif

  // Pass ID to fragment shader
  v_id = a_id;
  v_opacity = a_opacity;

  // Pass pixel size for layers that need pixel-mode calculations
  // Multiply by 2 because 'size' is half-width (offset from center), not full diameter
  v_pixelSize = size * 2.0;

  // Conversion factor from screen pixels to UV units
  // Same derivation as v_antialiasingWidth which represents ~1 pixel in UV space
  // P pixels in UV space = P * u_correctionRatio / size
  v_pixelToUV = u_correctionRatio / size;

  // We use an antialiasing width of 1px (so v_pixelToUV)
  v_antialiasingWidth = v_pixelToUV;

  // Pass layer attributes to fragment shader (fetched from texture)
`).concat(c,`
}
`);return h}function Uc(n,a,t){var e=arguments.length>3&&arguments[3]!==void 0?arguments[3]:!0,r=a.map(function(g,m){var v="layer_".concat(g.name),p=[].concat(q(g.attributes.map(function(b){return"v_".concat(b.name.replace(/^a_/,""))})),q(g.uniforms.map(function(b){return b.name}))).join(", ");return"  // Layer ".concat(m+1,": ").concat(g.name,`
  color = blendOver(color, `).concat(v,"(").concat(p,"));")}).join(`

`),i=new Set(["u_correctionRatio"]),o=new Set,s=n.flatMap(function(g){return g.uniforms}).filter(function(g){return i.has(g.name)||o.has(g.name)?!1:(o.add(g.name),!0)}).map(function(g){return"uniform ".concat(g.type," ").concat(g.name,";")}).join(`
`),l=a.flatMap(function(g){return g.uniforms}).filter(function(g){return i.has(g.name)||o.has(g.name)?!1:(o.add(g.name),!0)}).map(function(g){return"uniform ".concat(g.type," ").concat(g.name,";")}).join(`
`),u=new Set,d=ha(n,a).flatMap(function(g){return g.attributes}).filter(function(g){var m=g.name.replace(/^a_/,"");return u.has(m)?!1:(u.add(m),!0)}).map(function(g){var m=g.name.replace(/^a_/,""),v=g.size===1?"float":"vec".concat(g.size);return"in ".concat(v," v_").concat(m,";")}).join(`
`),c=br(n),h=Ec(n,t),f=`#version 300 es
precision highp float;

// Standard varyings
in vec2 v_uv;
in vec4 v_id;
in float v_opacity;
in float v_antialiasingWidth;
in float v_pixelSize;
in float v_pixelToUV;
in float v_shapeId;  // Shape ID for multi-shape programs

// Standard uniforms (needed for some layer calculations like pixel-mode borders)
uniform float u_correctionRatio;
#ifdef PICKING_MODE
uniform float u_pickingPadding;
#endif

// Shape uniforms
`.concat(s,`

// Layer uniforms
`).concat(l,`

// Layer varyings
`).concat(d,`

// Fragment output (single target - picking handled via separate pass)
out vec4 fragColor;

// LayerContext struct - provides rendering context to all layers
struct LayerContext {
  float sdf;             // Signed distance from shape boundary (negative inside)
  vec2 uv;               // UV coordinates [-1, 1], center at (0,0)
  float shapeSize;       // Effective shape size (~diameter) in UV space (1.0 - aaWidth)
  float shapeHalfSize;   // Effective shape half size (~radius) in UV space
  float pixelSize;       // Node full size (~diameter) in screen pixels
  float aaWidth;         // Anti-aliasing width for smooth transitions
  float correctionRatio; // Scaling factor for consistent rendering across zoom levels
  float pixelToUV;       // Conversion factor: multiply screen pixels by this to get UV units
  float inradiusFactor;  // Ratio of inradius to circumradius (shape depth factor)
};

LayerContext context;  // Global instance, populated before layer calls

// Alpha "over" compositing for layer blending
vec4 blendOver(vec4 bg, vec4 fg) {
  float a = fg.a;
  return vec4(mix(bg.rgb, fg.rgb, a), bg.a + a * (1.0 - bg.a));
}

// SDF shape functions
`).concat(c,`

// Shape selector function (sets context.sdf and context.inradiusFactor)
`).concat(h,`

// Layer functions
`).concat(a.map(function(g){return g.glsl}).join(`

`),`

void main() {
  // 1. Setup LayerContext (available to all layer functions)
  context.shapeSize = 1.0 - v_antialiasingWidth;
  context.shapeHalfSize = context.shapeSize * 0.5;
  context.pixelSize = v_pixelSize;
  context.uv = v_uv;
  context.aaWidth = v_antialiasingWidth;
  context.correctionRatio = u_correctionRatio;
  context.pixelToUV = v_pixelToUV;

  // Query shape SDF based on shapeId (sets context.sdf and context.inradiusFactor)
  queryNodeSDF(int(v_shapeId), v_uv, context.shapeSize);

  // 2. Early discard for pixels fully outside the shape (with AA margin)
  // In PICKING_MODE, allow extra fragments up to the picking padding distance
  #ifdef PICKING_MODE
    if (context.sdf > u_pickingPadding * v_pixelToUV + context.aaWidth) discard;
  #else
    if (context.sdf > context.aaWidth) discard;
  #endif

  // 3. Apply layers sequentially with "over" compositing
  vec4 color = vec4(0.0);

`).concat(r,`

  #ifdef PICKING_MODE
    // Picking pass: output node ID for pixels within the picking area.
    if (context.sdf > u_pickingPadding * v_pixelToUV) discard;
    fragColor = v_id;
  #else
`).concat(e?`    // Visual pass: apply antialiasing at shape boundary, node opacity once
    // smoothstep provides smooth transition from opaque to transparent
    float alpha = smoothstep(context.aaWidth, -context.aaWidth, context.sdf) * v_opacity;`:`    // Visual pass: hard-edged (no anti-aliasing gradient) shape boundary, node opacity applied once
    float alpha = (context.sdf < 0.0 ? 1.0 : 0.0) * v_opacity;`,`
    // Mix with transparent to fade both color AND alpha together (avoids bright halo)
    fragColor = mix(vec4(0.0), color, alpha);
  #endif
}
`);return f}function Oc(n,a){var t=new Set;return t.add("u_matrix"),t.add("u_sizeRatio"),t.add("u_correctionRatio"),t.add("u_cameraAngle"),t.add("u_pickingPadding"),t.add("u_nodeDataTexture"),t.add("u_nodeDataTextureWidth"),t.add("u_layerAttributeTexture"),t.add("u_layerAttributeTextureWidth"),t.add("u_layerAttributeTexelsPerNode"),n.forEach(function(e){e.uniforms.forEach(function(r){return t.add(r.name)})}),a.forEach(function(e){e.uniforms.forEach(function(r){return t.add(r.name)})}),Array.from(t)}function Wc(n){var a=WebGL2RenderingContext,t=a.UNSIGNED_BYTE,e=a.FLOAT;return[{name:"a_nodeIndex",size:1,type:e},{name:"a_id",size:4,type:t,normalized:!0},{name:"a_opacity",size:1,type:e}]}function _o(n){var a=n.shapes,t=n.layers,e=n.shapeGlobalIds,r=n.antialias,i=r===void 0?!0:r;return{vertexShader:Bc(a,t),fragmentShader:Uc(a,t,e,i),uniforms:Oc(a,t),attributes:Wc()}}function zo(n,a,t){var e=Ut(n,a),r=e.specs;return Object.keys(r).map(function(i){return"flat ".concat(t," ").concat(r[i].size===1?"float":"vec".concat(r[i].size)," v_").concat(i,";")}).join(`
`)}function Hc(n){var a,t,e=n.shapes,r=n.layers,i=n.shapeGlobalIds,o=Mt(Ut(e,r),{varPrefix:"nodeAttr",baseTexelExpr:"nodeIdx * u_layerAttributeTexelsPerNode",textureWidthUniform:"u_layerAttributeTextureWidth",textureSamplerUniform:"u_layerAttributeTexture"}),s=e.length===1?"float inradiusFactor = ".concat(he((a=e[0].inradiusFactor)!==null&&a!==void 0?a:1),";"):"float inradiusFactor = ".concat(he((t=e[0].inradiusFactor)!==null&&t!==void 0?t:1),`;
  switch (int(shapeId)) {
`).concat(e.map(function(u,d){var c,h=i?i[d]:d;return"    case ".concat(h,": inradiusFactor = ").concat(he((c=u.inradiusFactor)!==null&&c!==void 0?c:1),"; break;")}).join(`
`),`
    default: break;
  }`),l=`#version 300 es

in float a_nodeIndex;
in float a_labelWidth;
in float a_labelHeight;
in float a_textHeight;
in float a_positionMode;
in float a_labelAngle;
in vec4 a_backdropColor;
in vec4 a_backdropShadowColor;
in float a_backdropShadowBlur;
in float a_backdropPadding;
in vec4 a_backdropBorderColor;
in vec4 a_backdropExtra; // [borderWidth, cornerRadius, labelPadding, area]
in vec2 a_labelBoxOffset;
in vec2 a_quadCorner;

uniform mat3 u_matrix;
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_cameraAngle;
uniform vec2 u_resolution;
uniform float u_pixelRatio;
uniform float u_labelMargin;
uniform float u_zoomLabelSizeRatio;
uniform float u_labelPixelSnapping;
uniform sampler2D u_nodeDataTexture;
uniform int u_nodeDataTextureWidth;
uniform sampler2D u_nodeFrameTexture;
uniform int u_nodeFrameTextureWidth;
uniform sampler2D u_layerAttributeTexture;
uniform int u_layerAttributeTextureWidth;
uniform int u_layerAttributeTexelsPerNode;

out vec2 v_uv;
out vec2 v_nodeCenter;
out float v_nodeRadius;
out vec2 v_labelCenter;
out vec2 v_labelHalfSize;
out float v_aaWidth;
out float v_shapeId;
out float v_nodeRotation;
out float v_labelAngle;
out vec4 v_backdropColor;
out vec4 v_backdropShadowColor;
out float v_backdropShadowBlur;
out float v_backdropPadding;
out vec4 v_backdropBorderColor;
out float v_backdropBorderWidth;
out float v_backdropCornerRadius;
out float v_backdropArea;
`.concat(zo(e,r,"out"),`

`).concat($e,`
`).concat(dt,`
`).concat(Bt,`

void main() {
  int nodeIdx = int(a_nodeIndex);
`).concat(o.fetchCode,`
`).concat(o.varyingAssignments,`

  // Node data: (x, y, size, shapeId). shapeId (global) is forwarded to the
  // fragment shader, which keeps the shape SDF for the outline.
  vec4 nodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx);
  vec2 nodePosition = nodeData.xy;
  float nodeSize = nodeData.z;
  float shapeId = nodeData.w;

  // Per-node rotation alignment (0 = viewport, 1 = graph). nodeRotation drives
  // the fragment's shape outline; labelRotation turns the label box with camera.
  vec4 nodeFlags = readNodeFlags(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx);
  float nodeRotation = nodeFlags.r;
  float labelRotation = nodeFlags.g;
  v_nodeRotation = nodeRotation;

  `).concat(Fo,`
  // CSS pixel attributes are multiplied by u_pixelRatio to match nodeRadiusPixels,
  // which is already in physical pixels (nodeRadiusNDC * u_resolution.x / 2.0).
  float padding = a_backdropPadding * u_pixelRatio;
  float shadowBlur = a_backdropShadowBlur * u_pixelRatio;
  // Unpack a_backdropExtra: [borderWidth, cornerRadius, labelPadding, area]
  float borderWidth = a_backdropExtra.x * u_pixelRatio;
  float cornerRadius = a_backdropExtra.y * u_pixelRatio;
  float labelPad = a_backdropExtra.z * u_pixelRatio;
  float backdropArea = a_backdropExtra.w;
  // Use 2x shadowBlur so the Gaussian fully decays before the quad edge
  float totalExpansion = shadowBlur * 2.0 + borderWidth;
  float enlargedRadius = nodeRadiusPixels + padding;

  // Circumscribed radius for the quad bounds. Non-circular shapes reach past
  // their inradius out to their circumradius (= enlargedRadius / inradiusFactor),
  // in any direction once rotated. The axis-aligned quad must contain that, or
  // the fill/shadow gets clipped (square corners, triangle tip, etc.).
  `).concat(s,`
  float boundRadius = enlargedRadius / inradiusFactor;

  // Apply zoom-dependent label size scaling
  float zoomScale = u_zoomLabelSizeRatio;
  float labelW = a_labelWidth * zoomScale * u_pixelRatio;
  float labelH = a_labelHeight * zoomScale * u_pixelRatio;
  float labelMargin = u_labelMargin * zoomScale * u_pixelRatio;

  // Only apply labelPad when a label is actually present
  float effectiveLabelPad = labelW > 0.0 ? labelPad : 0.0;
  vec2 labelHalfSize = vec2(labelW * 0.5 + effectiveLabelPad, labelH * 0.5 + effectiveLabelPad);
  vec2 labelOffset = vec2(0.0);

  // Effective label angle: intrinsic angle plus the camera angle when the label
  // is graph-aligned, so the box orbits the node in lockstep with the frame-pass.
  float labelAngle = a_labelAngle - labelRotation * u_cameraAngle;
  float la_c = cos(labelAngle);
  float la_s = sin(labelAngle);
  mat2 labelRotMat = mat2(la_c, -la_s, la_s, la_c);

  vec3 nodeClip = u_matrix * vec3(nodePosition, 1.0);
  vec2 snapDelta = vec2(0.0);

  if (labelW > 0.0) {
    // labelW > 0.0 means this node's label is displayed, so the frame-pass wrote
    // its edge distance this frame.
    float edgeDistPixels = nodeRadiusPixels * readFrameTexel(u_nodeFrameTexture, u_nodeFrameTextureWidth, nodeIdx).r;
    // labelMargin matches the label shader's margin (gap from node edge to text)
    float labelStart = edgeDistPixels + labelMargin;
    // Above/below center on the actual glyph height, not the font line box, so
    // the box stays aligned with the rendered text (matches labelBoxCenter()).
    float textHalf = a_textHeight * zoomScale * u_pixelRatio * 0.5;

    // Snap node center to pixel grid so label/backdrop/attachment move as a unit
    vec2 nodeScreen = vec2(
      (nodeClip.x + 1.0) * u_resolution.x,
      (1.0 - nodeClip.y) * u_resolution.y
    ) * 0.5;
    snapDelta = (round(nodeScreen) - nodeScreen) * u_labelPixelSnapping;

    if (a_positionMode < 0.5) {
      // Right: box spans from node center to text end + padding
      float boxRightEdge = labelStart + labelW + labelPad;
      labelOffset = vec2(boxRightEdge * 0.5, 0.0);
      labelHalfSize.x = boxRightEdge * 0.5;
    } else if (a_positionMode < 1.5) {
      // Left: mirror of right
      float boxLeftEdge = labelStart + labelW + labelPad;
      labelOffset = vec2(-boxLeftEdge * 0.5, 0.0);
      labelHalfSize.x = boxLeftEdge * 0.5;
    } else if (a_positionMode < 2.5) {
      // Above: text bottom at labelStart, centered horizontally
      labelOffset = vec2(0.0, -(labelStart + textHalf));
    } else if (a_positionMode < 3.5) {
      // Below: text top at labelStart, centered horizontally
      labelOffset = vec2(0.0, labelStart + textHalf);
    }
    // over (>=4): labelOffset stays (0,0) \u2014 text centered on the node.

    // The attachment-cover shift is in label space (like the attachment itself),
    // so rotate it together with the position offset \u2014 otherwise the box drifts
    // off the attachment as the label angle grows.
    labelOffset = labelRotMat * (labelOffset + a_labelBoxOffset * zoomScale * u_pixelRatio);
  }

  // For node-only mode, zero out label dimensions
  if (backdropArea > 0.5 && backdropArea < 1.5) {
    labelHalfSize = vec2(0.0);
    labelOffset = vec2(0.0);
  }

  vec2 minBound, maxBound;

  bool hasLabelBounds = labelW > 0.0 && (backdropArea > 1.5 || backdropArea < 0.5);

  if (hasLabelBounds) {
    // Union with label bounds (area=both) or label-only bounds (area=label)
    vec2 labelMin, labelMax;

    if (a_labelAngle != 0.0) {
      vec2 corner1 = labelOffset + labelRotMat * vec2(-labelHalfSize.x, -labelHalfSize.y);
      vec2 corner2 = labelOffset + labelRotMat * vec2(labelHalfSize.x, -labelHalfSize.y);
      vec2 corner3 = labelOffset + labelRotMat * vec2(labelHalfSize.x, labelHalfSize.y);
      vec2 corner4 = labelOffset + labelRotMat * vec2(-labelHalfSize.x, labelHalfSize.y);
      labelMin = min(min(corner1, corner2), min(corner3, corner4));
      labelMax = max(max(corner1, corner2), max(corner3, corner4));
    } else {
      labelMin = labelOffset - labelHalfSize;
      labelMax = labelOffset + labelHalfSize;
    }

    if (backdropArea > 1.5) {
      // Label-only: bounds from label rect only
      minBound = labelMin - totalExpansion;
      maxBound = labelMax + totalExpansion;
    } else {
      // Both: union of node + label
      minBound = min(-vec2(boundRadius), labelMin) - totalExpansion;
      maxBound = max(vec2(boundRadius), labelMax) + totalExpansion;
    }
  } else {
    // Node-only or no visible label
    float totalRadius = boundRadius + totalExpansion;
    minBound = -vec2(totalRadius);
    maxBound = vec2(totalRadius);
  }

  vec2 quadSize = maxBound - minBound;
  vec2 quadCenter = (minBound + maxBound) * 0.5;

  vec2 localPos = quadCenter + a_quadCorner * quadSize * 0.5 + snapDelta;
  vec2 ndcOffset = localPos * 2.0 / u_resolution;
  ndcOffset.y = -ndcOffset.y;

  gl_Position = vec4(nodeClip.xy + ndcOffset, 0.0, 1.0);

  v_uv = localPos;
  v_nodeCenter = vec2(0.0);
  v_nodeRadius = nodeRadiusPixels;
  v_labelCenter = labelOffset;
  v_labelHalfSize = labelHalfSize;
  v_aaWidth = 1.0;
  v_shapeId = shapeId;
  v_labelAngle = labelAngle;
  v_backdropColor = a_backdropColor;
  v_backdropShadowColor = a_backdropShadowColor;
  v_backdropShadowBlur = a_backdropShadowBlur;
  v_backdropPadding = a_backdropPadding;
  v_backdropBorderColor = a_backdropBorderColor;
  v_backdropBorderWidth = borderWidth;
  v_backdropCornerRadius = cornerRadius;
  v_backdropArea = backdropArea;
}
`);return l}function $c(n){var a=n.shapes,t=n.layers,e=n.shapeGlobalIds,r=br(a),i=fn(a).map(function(h){return"uniform ".concat(h.type," ").concat(h.name,";")}).join(`
`),o=function(f){return sa(f,"nodeUV","1.0")},s;if(a.length===1)s="float nodeSdfNormalized = ".concat(o(a[0]),";");else{var l=a.map(function(h,f){var g=e?e[f]:f;return"    case ".concat(g,": nodeSdfNormalized = ").concat(o(h),"; break;")}).join(`
`),u=o(a[0]);s=`float nodeSdfNormalized;
  int shapeId = int(v_shapeId);
  switch (shapeId) {
`.concat(l,`
    default: nodeSdfNormalized = `).concat(u,`;
  }`)}var d=`float effectiveRadius = max(enlargedRadius - cornerRadius, 0.01);
  float ca = u_cameraAngle * v_nodeRotation;
  float ca_c = cos(ca);
  float ca_s = sin(ca);
  vec2 rotatedScreenUV = mat2(ca_c, -ca_s, ca_s, ca_c) * screenUV;
  vec2 nodeUV = vec2(rotatedScreenUV.x, -rotatedScreenUV.y) / effectiveRadius;`,c=`#version 300 es
precision highp float;

in vec2 v_uv;
in vec2 v_nodeCenter;
in float v_nodeRadius;
in vec2 v_labelCenter;
in vec2 v_labelHalfSize;
in float v_aaWidth;
in float v_shapeId;
in float v_nodeRotation;
in float v_labelAngle;
in vec4 v_backdropColor;
in vec4 v_backdropShadowColor;
in float v_backdropShadowBlur;
in float v_backdropPadding;
in vec4 v_backdropBorderColor;
in float v_backdropBorderWidth;
in float v_backdropCornerRadius;
in float v_backdropArea;
`.concat(zo(a,t,"in"),`

uniform float u_cameraAngle;
`).concat(i,`

layout(location = 0) out vec4 fragColor;
layout(location = 1) out vec4 fragPicking;

`).concat(r,`
`).concat(wc,`
`).concat(Rc,`
`).concat(Dc,`
`).concat(Lc,`

void main() {
  vec4 backdropColor = v_backdropColor;
  vec4 shadowColor = v_backdropShadowColor;
  float shadowBlur = v_backdropShadowBlur;
  float padding = v_backdropPadding;
  vec4 borderColor = v_backdropBorderColor;
  float borderWidth = v_backdropBorderWidth;
  float cornerRadius = v_backdropCornerRadius;

  float enlargedRadius = v_nodeRadius + padding;
  vec2 screenUV = v_uv - v_nodeCenter;
  `).concat(d,`

  // Query the correct shape SDF based on shapeId
  `).concat(s,`
  float nodeSdfPixels = nodeSdfNormalized * effectiveRadius - cornerRadius;

  // Label SDF with optional corner radius and rotation
  float labelSdfPixels;
  if (v_labelHalfSize.x > 0.0) {
    vec2 labelP = v_uv - v_labelCenter;
    labelSdfPixels = sdfRoundedRotatedBox(labelP, v_labelHalfSize, v_labelAngle, cornerRadius);
  } else {
    labelSdfPixels = 10000.0;
  }

  // Select area: 0=both, 1=node, 2=label
  float combinedSdf;
  if (v_backdropArea > 1.5) {
    combinedSdf = labelSdfPixels;
  } else if (v_backdropArea > 0.5) {
    combinedSdf = nodeSdfPixels;
  } else {
    combinedSdf = min(nodeSdfPixels, labelSdfPixels);
  }

  // Fill + border composite
  float outerEdge = smoothstep(v_aaWidth, -v_aaWidth, combinedSdf);
  vec4 background;
  if (borderWidth > 0.5) {
    float innerEdge = smoothstep(v_aaWidth, -v_aaWidth, combinedSdf + borderWidth);
    float fillAlpha = innerEdge * backdropColor.a;
    vec4 fill = vec4(backdropColor.rgb * fillAlpha, fillAlpha);
    float borderAlpha = (outerEdge - innerEdge) * borderColor.a;
    vec4 border = vec4(borderColor.rgb * borderAlpha, borderAlpha);
    background = fill + border * (1.0 - fill.a);
  } else {
    float fillAlpha = outerEdge * backdropColor.a;
    background = vec4(backdropColor.rgb * fillAlpha, fillAlpha);
  }

  // Gaussian-like shadow falloff (mimics canvas shadowBlur)
  vec4 shadow = vec4(0.0);
  float sigma = shadowBlur / 2.5;
  if (sigma > 0.001) {
    float shadowDist = max(0.0, combinedSdf);
    float shadowAlpha = exp(-(shadowDist * shadowDist) / (2.0 * sigma * sigma)) * shadowColor.a;
    shadow = vec4(shadowColor.rgb * shadowAlpha, shadowAlpha);
  }

  fragColor = background + shadow * (1.0 - background.a);
  fragPicking = vec4(0.0);
}
`);return c}function Vc(n){var a=["u_matrix","u_sizeRatio","u_correctionRatio","u_cameraAngle","u_resolution","u_pixelRatio","u_labelMargin","u_zoomLabelSizeRatio","u_labelPixelSnapping","u_nodeDataTexture","u_nodeDataTextureWidth","u_nodeFrameTexture","u_nodeFrameTextureWidth","u_layerAttributeTexture","u_layerAttributeTextureWidth","u_layerAttributeTexelsPerNode"],t=z(fn(n)),e;try{for(t.s();!(e=t.n()).done;){var r=e.value;a.includes(r.name)||a.push(r.name)}}catch(i){t.e(i)}finally{t.f()}return a}function jc(n){return{vertexShader:Hc(n),fragmentShader:$c(n),uniforms:Vc(n.shapes)}}function qc(n,a,t,e){var r,i,o=e.label,s=o===void 0?{}:o,l=e.shapes,u=e.layers,d=e.getAttributeTexture,c=e.shapeGlobalIds;if(l.length===0)throw new Error("createBackdropProgram: at least one shape must be provided in 'shapes'");var h=(r=s.margin)!==null&&r!==void 0?r:5,f=(i=s.zoomToLabelSizeRatioFunction)!==null&&i!==void 0?i:function(){return 1},g={shapes:l,layers:u,shapeGlobalIds:c},m=jc(g),v=(function(p){function b(){var y;J(this,b);for(var _=arguments.length,x=new Array(_),T=0;T<_;T++)x[T]=arguments[T];return y=le(this,b,[].concat(x)),A(y,"totalBackdropCount",0),A(y,"bufferCapacity",0),y}return ue(b,p),ee(b,[{key:"getDefinition",value:function(){var _=WebGL2RenderingContext,x=_.FLOAT,T=_.TRIANGLE_STRIP;return{VERTICES:4,VERTEX_SHADER_SOURCE:m.vertexShader,FRAGMENT_SHADER_SOURCE:m.fragmentShader,METHOD:T,UNIFORMS:m.uniforms,ATTRIBUTES:[{name:"a_nodeIndex",size:1,type:x},{name:"a_labelWidth",size:1,type:x},{name:"a_labelHeight",size:1,type:x},{name:"a_textHeight",size:1,type:x},{name:"a_positionMode",size:1,type:x},{name:"a_labelAngle",size:1,type:x},{name:"a_backdropColor",size:4,type:x},{name:"a_backdropShadowColor",size:4,type:x},{name:"a_backdropShadowBlur",size:1,type:x},{name:"a_backdropPadding",size:1,type:x},{name:"a_backdropBorderColor",size:4,type:x},{name:"a_backdropExtra",size:4,type:x},{name:"a_labelBoxOffset",size:2,type:x}],CONSTANT_ATTRIBUTES:[{name:"a_quadCorner",size:2,type:x}],CONSTANT_DATA:[[-1,-1],[1,-1],[-1,1],[1,1]]}}},{key:"processBackdrop",value:function(_,x){var T=this.floats,w=this.STRIDE,S=_*w;T[S++]=x.nodeIndex,T[S++]=x.labelWidth,T[S++]=x.labelHeight,T[S++]=x.textHeight,T[S++]=Gt[x.position],T[S++]=x.labelAngle,T[S++]=x.backdropColor[0],T[S++]=x.backdropColor[1],T[S++]=x.backdropColor[2],T[S++]=x.backdropColor[3],T[S++]=x.backdropShadowColor[0],T[S++]=x.backdropShadowColor[1],T[S++]=x.backdropShadowColor[2],T[S++]=x.backdropShadowColor[3],T[S++]=x.backdropShadowBlur,T[S++]=x.backdropPadding,T[S++]=x.backdropBorderColor[0],T[S++]=x.backdropBorderColor[1],T[S++]=x.backdropBorderColor[2],T[S++]=x.backdropBorderColor[3],T[S++]=x.backdropBorderWidth,T[S++]=x.backdropCornerRadius,T[S++]=x.backdropLabelPadding,T[S++]=x.backdropArea,T[S++]=x.labelBoxOffset[0],T[S++]=x.labelBoxOffset[1]}},{key:"setUniforms",value:function(_,x){var T=x.gl,w=x.uniformLocations;T.uniformMatrix3fv(w.u_matrix,!1,_.matrix),T.uniform1f(w.u_sizeRatio,_.sizeRatio),T.uniform1f(w.u_correctionRatio,_.correctionRatio),T.uniform1f(w.u_cameraAngle,_.cameraAngle),T.uniform2f(w.u_resolution,_.width*_.pixelRatio,_.height*_.pixelRatio),T.uniform1f(w.u_pixelRatio,_.pixelRatio),T.uniform1f(w.u_labelMargin,b.labelMargin),T.uniform1f(w.u_zoomLabelSizeRatio,1/f(_.zoomRatio)),T.uniform1f(w.u_labelPixelSnapping,_.labelPixelSnapping),T.uniform1i(w.u_nodeDataTexture,_.nodeDataTextureUnit),T.uniform1i(w.u_nodeDataTextureWidth,_.nodeDataTextureWidth),T.uniform1i(w.u_nodeFrameTexture,_.nodeFrameTextureUnit),T.uniform1i(w.u_nodeFrameTextureWidth,_.nodeFrameTextureWidth);var S=d();w.u_layerAttributeTexture&&S&&(S.bind(tt),T.uniform1i(w.u_layerAttributeTexture,tt),T.uniform1i(w.u_layerAttributeTextureWidth,S.getTextureWidth()),T.uniform1i(w.u_layerAttributeTexelsPerNode,S.getTexelsPerItem()));var D=z(fn(l)),k;try{for(D.s();!(k=D.n()).done;){var R=k.value;this.setTypedUniform(R,x)}}catch(E){D.e(E)}finally{D.f()}}},{key:"hasNothingToRender",value:function(){return this.totalBackdropCount===0}},{key:"drawWebGL",value:function(_,x){var T=x.gl;this.totalBackdropCount!==0&&(this.isInstanced?T.drawArraysInstanced(_,0,this.VERTICES,this.totalBackdropCount):T.drawArrays(_,0,this.totalBackdropCount*this.VERTICES))}},{key:"reallocate",value:function(_){this.totalBackdropCount=_,_>this.bufferCapacity&&(this.bufferCapacity=Math.max(_,Math.ceil(this.bufferCapacity*1.5)||10),pe(b,"reallocate",this,3)([this.bufferCapacity]))}}])})(ct);return A(v,"labelMargin",h),new v(n,a,t)}var Bo=(function(n){function a(){var t;J(this,a);for(var e=arguments.length,r=new Array(e),i=0;i<e;i++)r[i]=arguments[i];return t=le(this,a,[].concat(r)),A(t,"totalCharacterCount",0),A(t,"bufferCapacity",0),t}return ue(a,n),ee(a,[{key:"processLabel",value:function(e,r,i){if(i.hidden||!i.text)return 0;for(var o=i.text,s=o.length,l=0;l<s;l++){var u=o[l];this.processCharacter(r+l,i,u,l)}return s}},{key:"hasNothingToRender",value:function(){return this.totalCharacterCount===0}},{key:"drawWebGL",value:function(e,r){var i=r.gl;this.totalCharacterCount!==0&&(this.isInstanced?i.drawArraysInstanced(e,0,this.VERTICES,this.totalCharacterCount):i.drawArrays(e,0,this.totalCharacterCount*this.VERTICES))}},{key:"reallocate",value:function(e){this.totalCharacterCount=e,e>this.bufferCapacity&&(this.bufferCapacity=Math.max(e,Math.ceil(this.bufferCapacity*1.5)||1e3),pe(a,"reallocate",this,3)([this.bufferCapacity]))}}])})(ct);function Xc(){var n=`#version 300 es

in float a_nodeIndex;
in vec4 a_id;
in vec4 a_color;
in float a_labelWidth;
in float a_labelHeight;
in float a_textHeight;
in float a_positionMode;
in float a_labelAngle;
in float a_padding;
in vec2 a_quadCorner;

uniform mat3 u_matrix;
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_cameraAngle;
uniform vec2 u_resolution;
uniform float u_pixelRatio;
uniform float u_labelMargin;
uniform float u_zoomLabelSizeRatio;
uniform float u_labelPixelSnapping;
uniform float u_pickingPadding;
uniform sampler2D u_nodeDataTexture;
uniform int u_nodeDataTextureWidth;
uniform sampler2D u_nodeFrameTexture;
uniform int u_nodeFrameTextureWidth;

out vec4 v_id;
out vec4 v_color;

`.concat($e,`
`).concat(dt,`
`).concat(Bt,`
`).concat(No,`

void main() {
  int nodeIdx = int(a_nodeIndex);

  // Node data: (x, y, size, shapeId).
  vec4 nodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx);
  vec2 nodePosition = nodeData.xy;
  float nodeSize = nodeData.z;

  // Shape-aware edge distance, read once from the shared frame texture.
  float edgeDist = readFrameTexel(u_nodeFrameTexture, u_nodeFrameTextureWidth, nodeIdx).r;

  // Per-node label rotation alignment: 0 = viewport, 1 = label turns with camera.
  float labelRotation = readNodeFlags(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx).g;

  `).concat(Fo,`

  float zoomScale = u_zoomLabelSizeRatio;
  float labelW = a_labelWidth * zoomScale * u_pixelRatio;
  float labelH = a_labelHeight * zoomScale * u_pixelRatio;
  float labelMargin = u_labelMargin * zoomScale * u_pixelRatio;
#ifdef PICKING_MODE
  float padding = u_pickingPadding * u_pixelRatio;
#else
  float padding = a_padding * u_pixelRatio;
#endif

  if (labelW <= 0.0) {
    gl_Position = vec4(2.0, 0.0, 0.0, 1.0);
    v_id = vec4(0.0);
    v_color = vec4(0.0);
    return;
  }

  vec2 labelHalfSize = vec2(labelW * 0.5 + padding, labelH * 0.5 + padding);
  vec2 labelOffset = vec2(0.0);

  // Graph-aligned labels add the camera angle so the rect orbits with the text.
  float labelAngle = a_labelAngle - labelRotation * u_cameraAngle;
  float la_c = cos(labelAngle);
  float la_s = sin(labelAngle);
  mat2 labelRotMat = mat2(la_c, -la_s, la_s, la_c);

  vec3 nodeClip = u_matrix * vec3(nodePosition, 1.0);
  vec2 nodeScreen = vec2(
    (nodeClip.x + 1.0) * u_resolution.x,
    (1.0 - nodeClip.y) * u_resolution.y
  ) * 0.5;
  vec2 snapDelta = (round(nodeScreen) - nodeScreen) * u_labelPixelSnapping;

  if (a_positionMode < 4.0) {
    float labelStart = nodeRadiusPixels * edgeDist + labelMargin;
    float textHalf = a_textHeight * zoomScale * u_pixelRatio * 0.5;
    // Box center uses the text half-size; the padding expands the quad below.
    labelOffset = labelRotMat * labelBoxCenter(a_positionMode, labelStart, vec2(labelW * 0.5, labelH * 0.5), textHalf);
  }

  // Rotate the rect with the label so it stays aligned with the (rotated) text.
  vec2 localPos = labelOffset + labelRotMat * (a_quadCorner * labelHalfSize);
  vec2 ndcOffset = (localPos + snapDelta) * 2.0 / u_resolution;
  ndcOffset.y = -ndcOffset.y;

  gl_Position = vec4(nodeClip.xy + ndcOffset, 0.0, 1.0);
  v_id = a_id;
  v_color = a_color;
}
`);return n}var Kc=`#version 300 es
precision highp float;

in vec4 v_id;
in vec4 v_color;

out vec4 fragColor;

void main() {
  #ifdef PICKING_MODE
    fragColor = v_id;
  #else
    if (v_color.a <= 0.0) discard;
    // v_color is non-premultiplied RGBA (0-1); convert to premultiplied for blending
    fragColor = vec4(v_color.rgb * v_color.a, v_color.a);
  #endif
}
`;function Yc(n,a,t,e){var r,i,o=e.label,s=o===void 0?{}:o,l=(r=s.margin)!==null&&r!==void 0?r:zt,u=(i=s.zoomToLabelSizeRatioFunction)!==null&&i!==void 0?i:function(){return 1},d=Xc(),c=(function(h){function f(){var g;J(this,f);for(var m=arguments.length,v=new Array(m),p=0;p<m;p++)v[p]=arguments[p];return g=le(this,f,[].concat(v)),A(g,"totalCount",0),A(g,"bufferCapacity",0),g}return ue(f,h),ee(f,[{key:"getDefinition",value:function(){var m=WebGL2RenderingContext,v=m.FLOAT,p=m.UNSIGNED_BYTE,b=m.TRIANGLE_STRIP;return{VERTICES:4,VERTEX_SHADER_SOURCE:d,FRAGMENT_SHADER_SOURCE:Kc,METHOD:b,UNIFORMS:["u_matrix","u_sizeRatio","u_correctionRatio","u_cameraAngle","u_resolution","u_pixelRatio","u_labelMargin","u_zoomLabelSizeRatio","u_labelPixelSnapping","u_pickingPadding","u_nodeDataTexture","u_nodeDataTextureWidth","u_nodeFrameTexture","u_nodeFrameTextureWidth"],ATTRIBUTES:[{name:"a_nodeIndex",size:1,type:v},{name:"a_id",size:4,type:p,normalized:!0},{name:"a_color",size:4,type:p,normalized:!0},{name:"a_labelWidth",size:1,type:v},{name:"a_labelHeight",size:1,type:v},{name:"a_textHeight",size:1,type:v},{name:"a_positionMode",size:1,type:v},{name:"a_labelAngle",size:1,type:v},{name:"a_padding",size:1,type:v}],CONSTANT_ATTRIBUTES:[{name:"a_quadCorner",size:2,type:v}],CONSTANT_DATA:[[-1,-1],[1,-1],[-1,1],[1,1]]}}},{key:"processLabelBackground",value:function(m,v){var p=this.floats,b=this.ints,y=m*this.STRIDE;p[y++]=v.nodeIndex,b[y++]=v.id,p[y++]=v.color,p[y++]=v.labelWidth,p[y++]=v.labelHeight,p[y++]=v.textHeight,p[y++]=v.positionMode,p[y++]=v.labelAngle,p[y++]=v.padding}},{key:"setUniforms",value:function(m,v){var p=v.gl,b=v.uniformLocations;p.uniformMatrix3fv(b.u_matrix,!1,m.matrix),p.uniform1f(b.u_sizeRatio,m.sizeRatio),p.uniform1f(b.u_correctionRatio,m.correctionRatio),p.uniform1f(b.u_cameraAngle,m.cameraAngle),p.uniform2f(b.u_resolution,m.width*m.pixelRatio,m.height*m.pixelRatio),p.uniform1f(b.u_pixelRatio,m.pixelRatio),p.uniform1f(b.u_labelMargin,f.labelMargin),p.uniform1f(b.u_zoomLabelSizeRatio,1/u(m.zoomRatio)),p.uniform1f(b.u_labelPixelSnapping,m.labelPixelSnapping),p.uniform1f(b.u_pickingPadding,m.labelPickingPadding),p.uniform1i(b.u_nodeDataTexture,m.nodeDataTextureUnit),p.uniform1i(b.u_nodeDataTextureWidth,m.nodeDataTextureWidth),p.uniform1i(b.u_nodeFrameTexture,m.nodeFrameTextureUnit),p.uniform1i(b.u_nodeFrameTextureWidth,m.nodeFrameTextureWidth)}},{key:"hasNothingToRender",value:function(){return this.totalCount===0}},{key:"drawWebGL",value:function(m,v){var p=v.gl;this.totalCount!==0&&p.drawArraysInstanced(p.TRIANGLE_STRIP,0,this.VERTICES,this.totalCount)}},{key:"reallocate",value:function(m){this.totalCount=m,m>this.bufferCapacity&&(this.bufferCapacity=Math.max(m,Math.ceil(this.bufferCapacity*1.5)||10),pe(f,"reallocate",this,3)([this.bufferCapacity]))}}])})(ct);return A(c,"labelMargin",l),new c(n,a,t)}var Me={fontSize:64,buffer:8,radius:24,cutoff:.25,maxTextureSize:2048,debounceTimeout:100},ln=2,dn=1e20;function Zc(n,a,t,e,r){var i=n+r*4,o=document.createElement("canvas");o.width=i,o.height=i;var s=o.getContext("2d",{willReadFrequently:!0});return s.font="".concat(e," ").concat(t," ").concat(n,"px ").concat(a),s.textBaseline="alphabetic",s.textAlign="left",s.fillStyle="black",{ctx:s,canvasSize:i,gridOuter:new Float64Array(i*i),gridInner:new Float64Array(i*i),f:new Float64Array(i),z:new Float64Array(i+1),v:new Uint16Array(i)}}function Qc(n,a,t,e,r){var i=n.ctx,o=n.canvasSize,s=i.measureText(a),l=s.width,u=s.actualBoundingBoxAscent,d=s.actualBoundingBoxDescent,c=s.actualBoundingBoxLeft,h=s.actualBoundingBoxRight,f=Math.ceil(u),g=Math.ceil(c),m=Math.max(0,Math.min(o-t,Math.ceil(c)+Math.ceil(h))),v=Math.min(o-t,f+Math.ceil(d)),p=m+2*t,b=v+2*t,y=Math.max(p*b,0),_=new Uint8ClampedArray(y),x={data:_,width:p,height:b,glyphWidth:m,glyphHeight:v,glyphTop:f,glyphLeft:g,glyphAdvance:l};if(m===0||v===0)return x;var T=n.gridInner,w=n.gridOuter;i.clearRect(t,t,m,v),i.fillText(a,t+g,t+f);var S=i.getImageData(t,t,m,v);w.fill(dn,0,y),T.fill(0,0,y);for(var D=0;D<v;D++)for(var k=0;k<m;k++){var R=S.data[4*(D*m+k)+3]/255;if(R!==0){var E=(D+t)*p+k+t;if(R===1)w[E]=0,T[E]=dn;else{var C=.5-R;w[E]=C>0?C*C:0,T[E]=C<0?C*C:0}}}To(w,0,0,p,b,p,n.f,n.v,n.z),To(T,t,t,m,v,p,n.f,n.v,n.z);for(var L=0;L<y;L++){var I=Math.sqrt(w[L])-Math.sqrt(T[L]);_[L]=Math.round(255-255*(I/e+r))}return x}function To(n,a,t,e,r,i,o,s,l){for(var u=a;u<a+e;u++)So(n,t*i+u,i,r,o,s,l);for(var d=t;d<t+r;d++)So(n,d*i+a,1,e,o,s,l)}function So(n,a,t,e,r,i,o){i[0]=0,o[0]=-dn,o[1]=dn,r[0]=n[a];for(var s=1,l=0,u=0;s<e;s++){r[s]=n[a+s*t];var d=s*s;do{var c=i[l];u=(r[s]-r[c]+d-c*c)/(s-c)/2}while(u<=o[l]&&--l>-1);l++,i[l]=s,o[l]=u,o[l+1]=dn}for(var h=0,f=0;h<e;h++){for(;o[f+1]<h;)f++;var g=i[f],m=h-g;n[a+h*t]=r[g]+m*m}}var ut=(function(n){function a(){var t,e=arguments.length>0&&arguments[0]!==void 0?arguments[0]:{};return J(this,a),t=le(this,a),A(t,"fonts",new Map),A(t,"textures",[]),A(t,"cursor",{x:0,y:0,rowHeight:0,atlasIndex:0}),A(t,"pendingGlyphs",[]),A(t,"debounceTimer",null),t.options=U(U({},Me),e),t.canvas=document.createElement("canvas"),t.canvas.width=t.options.maxTextureSize,t.canvas.height=t.options.maxTextureSize,t.ctx=t.canvas.getContext("2d",{willReadFrequently:!0}),t.measureCanvas=document.createElement("canvas"),t.measureCtx=t.measureCanvas.getContext("2d"),t.textures.push(t.ctx.getImageData(0,0,1,1)),t}return ue(a,n),ee(a,[{key:"getFontKey",value:function(e){return"".concat(e.family,"-").concat(e.weight,"-").concat(e.style)}},{key:"registerFont",value:function(e){var r=this.getFontKey(e);if(this.fonts.has(r))return r;var i=Zc(this.options.fontSize,e.family,e.weight,e.style,this.options.buffer);return this.fonts.set(r,{descriptor:e,generator:i,glyphs:new Map}),r}},{key:"ensureGlyphs",value:function(e,r){var i=this.fonts.get(r);if(!i)throw new Error('Font "'.concat(r,'" is not registered. Call registerFont() first.'));var o=!1,s=z(e),l;try{for(s.s();!(l=s.n()).done;){var u=l.value,d=u.codePointAt(0);d!==void 0&&(i.glyphs.has(d)||(this.pendingGlyphs.push({fontKey:r,charCode:d}),o=!0))}}catch(c){s.e(c)}finally{s.f()}o&&this.scheduleTextureGeneration()}},{key:"measureText",value:function(e,r){var i=this.fonts.get(r);if(!i)throw new Error('Font "'.concat(r,'" is not registered.'));var o=i.descriptor,s=o.family,l=o.weight,u=o.style;return this.measureCtx.font="".concat(u," ").concat(l," ").concat(this.options.fontSize,"px ").concat(s),this.measureCtx.measureText(e).width}},{key:"getGlyph",value:function(e,r){var i=this.fonts.get(r);if(i)return i.glyphs.get(e)}},{key:"getTextures",value:function(){return this.textures}},{key:"getFontCount",value:function(){return this.fonts.size}},{key:"getGlyphCount",value:function(){var e=0,r=z(this.fonts.values()),i;try{for(r.s();!(i=r.n()).done;){var o=i.value;e+=o.glyphs.size}}catch(s){r.e(s)}finally{r.f()}return e}},{key:"hasPendingGlyphs",value:function(){return this.pendingGlyphs.length>0}},{key:"flush",value:function(){this.debounceTimer&&(clearTimeout(this.debounceTimer),this.debounceTimer=null),this.generateTextures()}},{key:"destroy",value:function(){this.debounceTimer&&clearTimeout(this.debounceTimer),this.fonts.clear(),this.textures=[],this.pendingGlyphs=[],this.removeAllListeners()}},{key:"scheduleTextureGeneration",value:function(){var e=this;this.debounceTimer===null&&(this.options.debounceTimeout===null?this.generateTextures():this.debounceTimer=setTimeout(function(){e.debounceTimer=null,e.generateTextures()},this.options.debounceTimeout))}},{key:"generateTextures",value:function(){if(this.pendingGlyphs.length!==0){var e=this.options,r=e.maxTextureSize,i=e.buffer,o=e.radius,s=e.cutoff,l=z(this.pendingGlyphs),u;try{for(l.s();!(u=l.n()).done;){var d=u.value,c=d.fontKey,h=d.charCode,f=this.fonts.get(c);if(!(!f||f.glyphs.has(h))){var g=String.fromCodePoint(h),m=Qc(f.generator,g,i,o,s),v=m.width,p=m.height;this.cursor.x+v+ln>r&&(this.cursor.x=0,this.cursor.y+=this.cursor.rowHeight+ln,this.cursor.rowHeight=0),this.cursor.y+p+ln>r&&(this.finalizeCurrentTexture(),this.cursor={x:0,y:0,rowHeight:0,atlasIndex:this.cursor.atlasIndex+1},this.ctx.clearRect(0,0,r,r));for(var b=m.data,y=new Uint8ClampedArray(v*p*4),_=0;_<b.length;_++){var x=_*4;y[x]=255,y[x+1]=255,y[x+2]=255,y[x+3]=b[_]}var T=new ImageData(y,v,p);this.ctx.putImageData(T,this.cursor.x,this.cursor.y);var w={charCode:h,width:m.glyphWidth,height:m.glyphHeight,bearingX:-m.glyphLeft-i,bearingY:m.glyphTop+i,advance:m.glyphAdvance,atlasX:this.cursor.x,atlasY:this.cursor.y,atlasWidth:v,atlasHeight:p,atlasIndex:this.cursor.atlasIndex};f.glyphs.set(h,w),this.cursor.x+=v+ln,this.cursor.rowHeight=Math.max(this.cursor.rowHeight,p)}}}catch(S){l.e(S)}finally{l.f()}this.finalizeCurrentTexture(),this.pendingGlyphs=[],this.emit(a.ATLAS_UPDATED_EVENT,{textures:this.textures,glyphCount:this.getGlyphCount()})}}},{key:"finalizeCurrentTexture",value:function(){var e=this.options.maxTextureSize,r=this.cursor.y>0||this.cursor.rowHeight>0,i=Math.min(e,Math.max(this.cursor.x,r?e:1)),o=Math.min(e,this.cursor.y+this.cursor.rowHeight+ln),s=this.ctx.getImageData(0,0,i,o);this.cursor.atlasIndex>=this.textures.length?this.textures.push(s):this.textures[this.cursor.atlasIndex]=s}}])})(Do.EventEmitter);A(ut,"ATLAS_UPDATED_EVENT","atlasUpdated");var Jc=Me.fontSize;function eh(){var n=`  // -------------------------------------------------------------------------
  // Step 3: Calculate position offset from the shared edge distance
  // -------------------------------------------------------------------------
  vec2 positionOffset = vec2(0.0);

  if (a_positionMode < 4.0) {
    vec2 screenDir = getLabelDirection(a_positionMode);
    float boundaryDistPixels = nodeRadiusPixels * edgeDist;
    positionOffset = screenDir * (boundaryDistPixels + margin);
  }`,a=`#version 300 es

// ============================================================================
// Attributes
// ============================================================================

// Per-character (instanced)
in float a_nodeIndex;        // Index into node data texture
in vec2 a_charOffset;        // Character offset from label origin (pixels)
in vec2 a_charSize;          // Character dimensions (pixels)
in vec4 a_texCoords;         // Atlas coords: (x, y, width, height) in pixels
in vec4 a_color;             // Text color (RGBA)
in float a_margin;           // Gap between node edge and label (pixels)
in float a_positionMode;     // Position: 0=right, 1=left, 2=above, 3=below, 4=over
in float a_labelWidth;       // Total label width (pixels)
in float a_labelHeight;      // Label height (pixels)
in float a_verticalCenter;   // Vertical center offset from baseline (pixels)
in float a_textHeight;       // Actual text height: maxAscent + maxDescent (pixels)
in float a_labelAngle;       // Label rotation angle (radians)

// Per-vertex (constant quad corners)
in vec2 a_quadCorner;        // Quad corner: [-1,-1], [1,-1], [-1,1], [1,1]

// ============================================================================
// Uniforms
// ============================================================================

uniform mat3 u_matrix;
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_cameraAngle;
uniform vec2 u_resolution;
uniform vec2 u_atlasSize;
uniform sampler2D u_nodeDataTexture;
uniform int u_nodeDataTextureWidth;
uniform sampler2D u_nodeFrameTexture;
uniform int u_nodeFrameTextureWidth;
uniform float u_zoomLabelSizeRatio;
uniform float u_labelPixelSnapping;
uniform float u_pixelRatio;

// ============================================================================
// Varyings
// ============================================================================

out vec2 v_texCoord;
out vec4 v_color;
out float v_fontScale;

// ============================================================================
// Constants
// ============================================================================

const float bias = 255.0 / 254.0;
const float ATLAS_FONT_SIZE = `.concat(he(Jc),`;

// ============================================================================
// Helper Functions
// ============================================================================

`).concat($e,`
`).concat(dt,`
`).concat(Bt,`
`).concat(Io,`

// ============================================================================
// Main
// ============================================================================

void main() {
  // -------------------------------------------------------------------------
  // Step 0: Fetch node data + shared edge distance from textures
  // -------------------------------------------------------------------------
  // Node-data texture format: vec4(x, y, size, shapeId)
  // 2D texture layout: texCoord = (index % width, index / width)
  int nodeIdx = int(a_nodeIndex);
  vec4 nodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx);
  vec2 a_anchorPosition = nodeData.xy;
  float a_nodeSize = nodeData.z;

  // Normalized edge distance from the shared frame texture (the frame-pass ran
  // the SDF search once; the label just reads the result).
  float edgeDist = readFrameTexel(u_nodeFrameTexture, u_nodeFrameTextureWidth, nodeIdx).r;

  // Per-node label rotation alignment: 0 = viewport, 1 = label turns with camera.
  float labelRotation = readNodeFlags(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx).g;

  // Apply zoom-dependent label size scaling
  // Positional values are in CSS pixels; multiply by u_pixelRatio to convert to
  // physical pixels, which is what the NDC conversion (/ u_resolution) expects.
  float zoomScale = u_zoomLabelSizeRatio;
  float margin = a_margin * zoomScale * u_pixelRatio;
  vec2 charOffset = a_charOffset * zoomScale * u_pixelRatio;
  vec2 charSize = a_charSize * zoomScale * u_pixelRatio;
  float labelWidth = a_labelWidth * zoomScale * u_pixelRatio;
  float labelHeight = a_labelHeight * zoomScale;

  // Font scale: ratio of CSS label size to the base atlas font size.
  // Divided by u_pixelRatio because the atlas is generated at ATLAS_FONT_SIZE * pixelRatio,
  // which cancels out the u_pixelRatio in the fragment shader's gamma formula and keeps
  // the anti-aliasing band width consistent across pixel densities.
  v_fontScale = a_labelHeight * zoomScale / (ATLAS_FONT_SIZE * u_pixelRatio);

  // -------------------------------------------------------------------------
  // Step 1: Transform node position to clip space
  // -------------------------------------------------------------------------
  vec3 anchorClip = u_matrix * vec3(a_anchorPosition, 1.0);

  // -------------------------------------------------------------------------
  // Step 2: Convert node size to screen pixels
  // -------------------------------------------------------------------------
  float matrixScaleX = length(vec2(u_matrix[0][0], u_matrix[1][0]));
  float nodeRadiusGraphSpace = a_nodeSize * u_correctionRatio / u_sizeRatio * 2.0;
  float nodeRadiusNDC = nodeRadiusGraphSpace * matrixScaleX;
  float nodeRadiusPixels = nodeRadiusNDC * u_resolution.x / 2.0;

`).concat(n,`

  // -------------------------------------------------------------------------
  // Step 4: Calculate final vertex position
  // -------------------------------------------------------------------------
  vec2 cornerOffset = (a_quadCorner + 1.0) * 0.5;
  vec2 charPixelPos = positionOffset + charOffset + cornerOffset * charSize;

  // Apply text alignment based on position mode
  float verticalCenter = a_verticalCenter * zoomScale * u_pixelRatio;
  float textHeight = a_textHeight * zoomScale * u_pixelRatio;
  float baselineToDescent = textHeight / 2.0 - verticalCenter;
  float baselineToAscent = textHeight / 2.0 + verticalCenter;

  if (a_positionMode < 0.5) {
    // Right: vertically center
    charPixelPos.y += verticalCenter;
  } else if (a_positionMode < 1.5) {
    // Left: right-align and vertically center
    charPixelPos.x -= labelWidth;
    charPixelPos.y += verticalCenter;
  } else if (a_positionMode < 2.5) {
    // Above: center horizontally, bottom of text at anchor
    charPixelPos.x -= labelWidth * 0.5;
    charPixelPos.y -= baselineToDescent;
  } else if (a_positionMode < 3.5) {
    // Below: center horizontally, top of text at anchor
    charPixelPos.x -= labelWidth * 0.5;
    charPixelPos.y += baselineToAscent;
  } else {
    // Over: center both
    charPixelPos.x -= labelWidth * 0.5;
    charPixelPos.y += verticalCenter;
  }

  // Apply label angle rotation. Graph-aligned labels add the camera angle so the
  // whole label orbits the node in lockstep with the frame-pass edge distance.
  float labelAngle = a_labelAngle - labelRotation * u_cameraAngle;
  float la_c = cos(labelAngle);
  float la_s = sin(labelAngle);
  mat2 labelRotMat = mat2(la_c, -la_s, la_s, la_c);
  charPixelPos = labelRotMat * charPixelPos;

  // Snap node center to pixel grid so label/backdrop/attachment move as a unit
  vec2 nodeScreen = vec2(
    (anchorClip.x + 1.0) * u_resolution.x,
    (1.0 - anchorClip.y) * u_resolution.y
  ) * 0.5;
  charPixelPos += (round(nodeScreen) - nodeScreen) * u_labelPixelSnapping;

  // Convert to NDC (flip Y: screen Y-down -> clip Y-up)
  vec2 ndcOffset = vec2(charPixelPos.x, -charPixelPos.y) * 2.0 / u_resolution;
  gl_Position = vec4(anchorClip.xy + ndcOffset, 0.0, 1.0);

  // -------------------------------------------------------------------------
  // Step 5: Texture coordinates
  // -------------------------------------------------------------------------
  v_texCoord = (a_texCoords.xy + cornerOffset * a_texCoords.zw) / u_atlasSize;

  // -------------------------------------------------------------------------
  // Step 6: Pass color
  // -------------------------------------------------------------------------
  v_color = a_color;
  v_color.a *= bias;
}
`);return a}function th(){var n=`#version 300 es
precision highp float;

in vec2 v_texCoord;
in vec4 v_color;
in float v_fontScale;

uniform sampler2D u_atlas;
uniform float u_gamma;
uniform float u_sdfBuffer;
uniform float u_pixelRatio;

// Fragment output (single target - picking handled via separate pass)
out vec4 fragColor;

void main() {
  #ifdef PICKING_MODE
    // Labels are not pickable - discard all fragments in picking mode
    fragColor = vec4(0.0);
    discard;
  #else
    // Sample SDF value from atlas (high = inside glyph, low = outside)
    float sdfValue = texture(u_atlas, v_texCoord).a;

    // Edge threshold: 1.0 - cutoff = 0.75 for default cutoff=0.25
    // This is where the glyph edge is located in the SDF
    float edgeThreshold = 1.0 - u_sdfBuffer;

    // Gamma controls the anti-aliasing band width.
    // Scale inversely with font scale so small labels get a wider AA band
    // (smoother) and large labels get a tighter band (sharper).
    float gamma = u_gamma / (u_pixelRatio * v_fontScale);

    // Pure gamma-based anti-aliasing using smoothstep
    // The AA band extends from (threshold - gamma) to (threshold + gamma)
    float alpha = smoothstep(edgeThreshold - gamma, edgeThreshold + gamma, sdfValue);

    // Premultiplied alpha output for correct blending
    float finalAlpha = v_color.a * alpha;
    fragColor = vec4(v_color.rgb * finalAlpha, finalAlpha);
  #endif
}
`;return n}function nh(){return["u_matrix","u_sizeRatio","u_correctionRatio","u_cameraAngle","u_resolution","u_atlasSize","u_atlas","u_gamma","u_sdfBuffer","u_pixelRatio","u_nodeDataTexture","u_nodeDataTextureWidth","u_nodeFrameTexture","u_nodeFrameTextureWidth","u_zoomLabelSizeRatio","u_labelPixelSnapping"]}function ah(){return{vertexShader:eh(),fragmentShader:th(),uniforms:nh()}}function rh(n,a,t,e){var r,i,o=e.label,s=o===void 0?{}:o,l=(r=s.margin)!==null&&r!==void 0?r:zt,u=(i=s.zoomToLabelSizeRatioFunction)!==null&&i!==void 0?i:function(){return 1},d=ah(),c=(function(h){function f(g,m,v){var p,b,y,_;if(J(this,f),_=le(this,f,[g,m,v]),A(_,"atlasTexture",null),A(_,"atlasNeedsUpdate",!1),A(_,"labelGlyphCache",new Map),_.atlasFontSize=Me.fontSize*sn(),_.atlasManager=new ut({fontSize:_.atlasFontSize}),_.gamma=.025,_.sdfBuffer=Me.cutoff,_.atlasTexture=g.createTexture(),!_.atlasTexture)throw new Error("NodeLabelProgram: failed to create atlas texture");g.bindTexture(g.TEXTURE_2D,_.atlasTexture),g.texParameteri(g.TEXTURE_2D,g.TEXTURE_WRAP_S,g.CLAMP_TO_EDGE),g.texParameteri(g.TEXTURE_2D,g.TEXTURE_WRAP_T,g.CLAMP_TO_EDGE),g.texParameteri(g.TEXTURE_2D,g.TEXTURE_MIN_FILTER,g.LINEAR),g.texParameteri(g.TEXTURE_2D,g.TEXTURE_MAG_FILTER,g.LINEAR),g.bindTexture(g.TEXTURE_2D,null),_.atlasManager.on(ut.ATLAS_UPDATED_EVENT,function(){_.atlasNeedsUpdate=!0});var x={family:((p=s.font)===null||p===void 0?void 0:p.family)||"sans-serif",weight:((b=s.font)===null||b===void 0?void 0:b.weight)||"normal",style:((y=s.font)===null||y===void 0?void 0:y.style)||"normal"};return _.defaultFontKey=_.atlasManager.registerFont(x),_}return ue(f,h),ee(f,[{key:"getDefinition",value:function(){var m=WebGL2RenderingContext,v=m.FLOAT,p=m.UNSIGNED_BYTE,b=m.TRIANGLE_STRIP;return{VERTICES:4,VERTEX_SHADER_SOURCE:d.vertexShader,FRAGMENT_SHADER_SOURCE:d.fragmentShader,METHOD:b,UNIFORMS:d.uniforms,ATTRIBUTES:[{name:"a_nodeIndex",size:1,type:v},{name:"a_charOffset",size:2,type:v},{name:"a_charSize",size:2,type:v},{name:"a_texCoords",size:4,type:v},{name:"a_color",size:4,type:p,normalized:!0},{name:"a_margin",size:1,type:v},{name:"a_positionMode",size:1,type:v},{name:"a_labelWidth",size:1,type:v},{name:"a_labelHeight",size:1,type:v},{name:"a_verticalCenter",size:1,type:v},{name:"a_textHeight",size:1,type:v},{name:"a_labelAngle",size:1,type:v}],CONSTANT_ATTRIBUTES:[{name:"a_quadCorner",size:2,type:v}],CONSTANT_DATA:[[-1,-1],[1,-1],[-1,1],[1,1]]}}},{key:"prepareLabelGlyphs",value:function(m,v){if(v.hidden||!v.text){this.labelGlyphCache.delete(m);return}var p=v.text,b=v.fontKey||this.defaultFontKey;this.atlasManager.ensureGlyphs(p,b);var y=[],_=[],x=0,T=0,w=0,S=z(p),D;try{for(S.s();!(D=S.n()).done;){var k=D.value,R=k.codePointAt(0);if(R===void 0){y.push(void 0),_.push(x);continue}var E=this.atlasManager.getGlyph(R,b);y.push(E),_.push(x),E&&(x+=E.advance,T=Math.max(T,E.bearingY),w=Math.max(w,E.atlasHeight-E.bearingY))}}catch(C){S.e(C)}finally{S.f()}this.labelGlyphCache.set(m,{glyphs:y,xOffsets:_,totalWidth:x,totalHeight:T+w,verticalCenterOffset:(T-w)/2})}},{key:"processCharacter",value:function(m,v,p,b){var y=this.floats,_=this.STRIDE,x=m*_,T=this.labelGlyphCache.get(v.parentKey);if(!T||!T.glyphs[b]){for(var w=0;w<_;w++)y[x+w]=0;return}var S=T.glyphs[b],D=T.xOffsets[b],k=v.size/this.atlasFontSize,R=De(v.color),E=x;y[E++]=v.nodeIndex,y[E++]=(D+S.bearingX)*k,y[E++]=-S.bearingY*k,y[E++]=S.atlasWidth*k,y[E++]=S.atlasHeight*k,y[E++]=S.atlasX,y[E++]=S.atlasY,y[E++]=S.atlasWidth,y[E++]=S.atlasHeight,y[E++]=R,y[E++]=v.margin,y[E++]=Gt[v.position],y[E++]=T.totalWidth*k,y[E++]=v.size,y[E++]=T.verticalCenterOffset*k,y[E++]=T.totalHeight*k,y[E++]=v.labelAngle}},{key:"processLabel",value:function(m,v,p){return this.prepareLabelGlyphs(m,p),pe(f,"processLabel",this,3)([m,v,p])}},{key:"updateAtlasTexture",value:function(){if(this.atlasNeedsUpdate){var m=this.normalProgram.gl,v=this.atlasManager.getTextures();if(v.length!==0){var p=v[0];m.bindTexture(m.TEXTURE_2D,this.atlasTexture),m.texImage2D(m.TEXTURE_2D,0,m.RGBA,p.width,p.height,0,m.RGBA,m.UNSIGNED_BYTE,p.data),m.bindTexture(m.TEXTURE_2D,null),this.atlasNeedsUpdate=!1}}}},{key:"setUniforms",value:function(m,v){var p=v.gl,b=v.uniformLocations;p.uniformMatrix3fv(b.u_matrix,!1,m.matrix),p.uniform1f(b.u_sizeRatio,m.sizeRatio),p.uniform1f(b.u_correctionRatio,m.correctionRatio),p.uniform1f(b.u_cameraAngle,m.cameraAngle),p.uniform2f(b.u_resolution,m.width*m.pixelRatio,m.height*m.pixelRatio);var y=this.atlasManager.getTextures();y.length>0?p.uniform2f(b.u_atlasSize,y[0].width,y[0].height):p.uniform2f(b.u_atlasSize,1,1),p.activeTexture(p.TEXTURE0),p.bindTexture(p.TEXTURE_2D,this.atlasTexture),p.uniform1i(b.u_atlas,0),b.u_nodeDataTexture!==void 0&&p.uniform1i(b.u_nodeDataTexture,m.nodeDataTextureUnit),b.u_nodeDataTextureWidth!==void 0&&p.uniform1i(b.u_nodeDataTextureWidth,m.nodeDataTextureWidth),p.uniform1i(b.u_nodeFrameTexture,m.nodeFrameTextureUnit),p.uniform1i(b.u_nodeFrameTextureWidth,m.nodeFrameTextureWidth),p.uniform1f(b.u_gamma,this.gamma),p.uniform1f(b.u_sdfBuffer,this.sdfBuffer),p.uniform1f(b.u_pixelRatio,m.pixelRatio),p.uniform1f(b.u_zoomLabelSizeRatio,1/f.zoomToLabelSizeRatioFunction(m.zoomRatio)),p.uniform1f(b.u_labelPixelSnapping,m.labelPixelSnapping)}},{key:"renderProgram",value:function(m,v){this.updateAtlasTexture(),this.atlasManager.hasPendingGlyphs()&&(this.atlasManager.flush(),this.updateAtlasTexture()),pe(f,"renderProgram",this,3)([m,v])}},{key:"registerFont",value:function(m){var v=arguments.length>1&&arguments[1]!==void 0?arguments[1]:"normal",p=arguments.length>2&&arguments[2]!==void 0?arguments[2]:"normal";return this.atlasManager.registerFont({family:m,weight:v,style:p})}},{key:"getAtlasManager",value:function(){return this.atlasManager}},{key:"measureLabel",value:function(m,v,p){var b=p||this.defaultFontKey;this.atlasManager.ensureGlyphs(m,b),this.atlasManager.hasPendingGlyphs()&&this.atlasManager.flush();var y=0,_=0,x=0,T=z(m),w;try{for(T.s();!(w=T.n()).done;){var S=w.value,D=S.codePointAt(0);if(D!==void 0){var k=this.atlasManager.getGlyph(D,b);k&&(y+=k.advance,_=Math.max(_,k.bearingY),x=Math.max(x,k.atlasHeight-k.bearingY))}}}catch(E){T.e(E)}finally{T.f()}var R=v/this.atlasFontSize;return{width:y*R,height:v,textHeight:(_+x)*R}}},{key:"ensureGlyphsReady",value:function(m,v){var p=v||this.defaultFontKey,b=z(m),y;try{for(b.s();!(y=b.n()).done;){var _=y.value;this.atlasManager.ensureGlyphs(_,p)}}catch(x){b.e(x)}finally{b.f()}this.atlasManager.flush()}},{key:"kill",value:function(){var m=this.normalProgram.gl;this.atlasTexture&&(m.deleteTexture(this.atlasTexture),this.atlasTexture=null),this.atlasManager.destroy(),this.labelGlyphCache.clear(),pe(f,"kill",this,3)([])}}])})(Bo);return A(c,"labelMargin",l),A(c,"zoomToLabelSizeRatioFunction",u),new c(n,a,t)}var ih=`#version 300 es
precision highp float;

in float v_edgeDist;

// R32F target: only the .r channel is stored.
out vec4 fragColor;

void main() {
  fragColor = vec4(v_edgeDist, 0.0, 0.0, 0.0);
}
`;function oh(n,a,t){var e=br(n),r=fn(n).map(function(g){return"uniform ".concat(g.type," ").concat(g.name,";")}).join(`
`),i=Cc(n,t),o=i.code,s=i.multiShape,l=Ut(n,a),u=Object.keys(l.specs).map(function(g){return"float v_".concat(g,";")}).join(`
`),d=Mt(l,{varPrefix:"nodeAttr",baseTexelExpr:"nodeIdx * u_layerAttributeTexelsPerNode",textureWidthUniform:"u_layerAttributeTextureWidth",textureSamplerUniform:"u_layerAttributeTexture"}),c=d.fetchCode,h=d.varyingAssignments,f=`#version 300 es
precision highp float;

uniform float u_cameraAngle;
uniform sampler2D u_nodeDataTexture;
uniform int u_nodeDataTextureWidth;
uniform float u_frameTextureWidth;
uniform float u_frameTextureHeight;
uniform sampler2D u_layerAttributeTexture;
uniform int u_layerAttributeTextureWidth;
uniform int u_layerAttributeTexelsPerNode;
`.concat(r,`

in float a_nodeIndex;     // node-data texture index (also the target frame texel)
in float a_positionMode;  // 0=right 1=left 2=above 3=below 4=over
in float a_labelAngle;    // intrinsic label angle (radians)

out float v_edgeDist;

// Shape attributes (plain globals: this pass is vertex-only)
`).concat(u,`

`).concat($e,`
`).concat(dt,`
`).concat(e,`
`).concat(o,`
`).concat(Io,`

void main() {
  int nodeIdx = int(a_nodeIndex);
`).concat(c,`
`).concat(h,`
  `).concat(s?`// Multi-shape: the shape id lives in the node-data texture's .w channel:
  g_shapeId = int(readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx).w);`:"// Single-shape mode, shape id not needed",`

  // Per-node rotation alignment (0 = viewport, 1 = graph).
  vec4 nodeFlags = readNodeFlags(u_nodeDataTexture, u_nodeDataTextureWidth, nodeIdx);
  float nodeRotation = nodeFlags.r;
  float labelRotation = nodeFlags.g;

  // Effective angle: intrinsic (style-given) plus the camera angle when the label
  // is graph-aligned. The companions place the box at this same angle.
  float effectiveAngle = a_labelAngle - labelRotation * u_cameraAngle;

  // The "over" mode (4) sits on the node center, so it has no edge distance.
  float edgeDist = 0.0;
  if (a_positionMode < 4.0) {
    vec2 screenDir = getLabelDirection(a_positionMode);
    // Rotate by the effective label angle. Inlined rather than via rotate2D()
    // because the shape SDFs (getShapeGLSLForShapes) already define that helper
    // for multi-shape programs, and redefining it would be a GLSL error.
    float ea_c = cos(effectiveAngle);
    float ea_s = sin(effectiveAngle);
    vec2 rotatedScreenDir = mat2(ea_c, -ea_s, ea_s, ea_c) * screenDir;
    // Screen (Y-down) -> SDF (Y-up).
    vec2 sdfDir = vec2(rotatedScreenDir.x, -rotatedScreenDir.y);
    // Counter-rotate into the shape's local frame for graph-aligned nodes, so the
    // boundary is queried against the shape's actual on-screen orientation.
    float nodeCa = -u_cameraAngle * nodeRotation;
    float nc = cos(nodeCa), ns = sin(nodeCa);
    sdfDir = mat2(nc, -ns, ns, nc) * sdfDir;
    edgeDist = findEdgeDistance(sdfDir, 1.0);
  }
  v_edgeDist = edgeDist;

  // Scatter to this node's texel center in the frame texture.
  float x = mod(a_nodeIndex, u_frameTextureWidth);
  float y = floor(a_nodeIndex / u_frameTextureWidth);
  vec2 ndc = (vec2(x, y) + 0.5) / vec2(u_frameTextureWidth, u_frameTextureHeight) * 2.0 - 1.0;
  gl_Position = vec4(ndc, 0.0, 1.0);
  gl_PointSize = 1.0;
}
`);return f}var Uo=(function(){function n(a,t){J(this,n),A(this,"uniformLocations",{});var e=t.shapes,r=t.layers,i=t.shapeGlobalIds;if(e.length===0)throw new Error("NodeLabelFramePass: at least one shape must be provided");this.gl=a,this.shapeUniforms=fn(e),this.hasAttributeData=Object.keys(Ut(e,r).offsets).length>0,this.vertexShader=pr(a,oh(e,r,i)),this.fragmentShader=vr(a,ih),this.program=mr(a,[this.vertexShader,this.fragmentShader]);var o=["u_cameraAngle","u_nodeDataTexture","u_nodeDataTextureWidth","u_frameTextureWidth","u_frameTextureHeight","u_layerAttributeTexture","u_layerAttributeTextureWidth","u_layerAttributeTexelsPerNode"].concat(q(this.shapeUniforms.map(function(p){return p.name}))),s=z(o),l;try{for(s.s();!(l=s.n()).done;){var u=l.value;this.uniformLocations[u]=a.getUniformLocation(this.program,u)}}catch(p){s.e(p)}finally{s.f()}var d=n.FLOATS_PER_POINT*4;this.vao=a.createVertexArray(),this.buffer=a.createBuffer(),a.bindVertexArray(this.vao),a.bindBuffer(a.ARRAY_BUFFER,this.buffer);var c=z([["a_nodeIndex",0],["a_positionMode",4],["a_labelAngle",8]]),h;try{for(c.s();!(h=c.n()).done;){var f=re(h.value,2),g=f[0],m=f[1],v=a.getAttribLocation(this.program,g);v>=0&&(a.enableVertexAttribArray(v),a.vertexAttribPointer(v,1,a.FLOAT,!1,d,m))}}catch(p){c.e(p)}finally{c.f()}a.bindVertexArray(null)}return ee(n,[{key:"run",value:function(t,e,r,i,o){if(e!==0){var s=this.gl;s.useProgram(this.program),s.bindVertexArray(this.vao),s.bindBuffer(s.ARRAY_BUFFER,this.buffer),s.bufferData(s.ARRAY_BUFFER,t.subarray(0,e*n.FLOATS_PER_POINT),s.DYNAMIC_DRAW);var l=this.uniformLocations;s.uniform1f(l.u_cameraAngle,i.cameraAngle),s.uniform1i(l.u_nodeDataTexture,i.nodeDataTextureUnit),s.uniform1i(l.u_nodeDataTextureWidth,i.nodeDataTextureWidth),s.uniform1f(l.u_frameTextureWidth,r.getTextureWidth()),s.uniform1f(l.u_frameTextureHeight,r.getTextureHeight()),this.hasAttributeData&&o&&(o.bind(tt),l.u_layerAttributeTexture&&s.uniform1i(l.u_layerAttributeTexture,tt),l.u_layerAttributeTextureWidth&&s.uniform1i(l.u_layerAttributeTextureWidth,o.getTextureWidth()),l.u_layerAttributeTexelsPerNode&&s.uniform1i(l.u_layerAttributeTexelsPerNode,o.getTexelsPerItem()));var u=z(this.shapeUniforms),d;try{for(u.s();!(d=u.n()).done;){var c=d.value;_r(s,this.uniformLocations[c.name],c)}}catch(h){u.e(h)}finally{u.f()}r.bindAsRenderTarget(),s.disable(s.BLEND),s.disable(s.DEPTH_TEST),s.drawArrays(s.POINTS,0,e),s.bindFramebuffer(s.FRAMEBUFFER,null),s.bindVertexArray(null)}}},{key:"kill",value:function(){var t=this.gl;t.deleteProgram(this.program),t.deleteShader(this.vertexShader),t.deleteShader(this.fragmentShader),t.deleteBuffer(this.buffer),t.deleteVertexArray(this.vao)}}])})();A(Uo,"FLOATS_PER_POINT",3);function Oo(n,a,t,e,r){var i,o=e.label,s=o===void 0?{}:o,l=e.shapes;if(l.length===0)throw new Error("createNodeProgram: at least one shape must be provided in 'shapes'");var u={},d=[],c;l.forEach(function(w,S){var D=_c(w);S===0&&(c=D),u[w.name]=S,d[S]=hn(D)});var h=q(e.layers),f=_o({shapes:l,layers:h,shapeGlobalIds:l.length>1?d:void 0,antialias:r}),g=rh(n,null,t,{label:s}),m=qc(n,null,t,{shapes:l,layers:h,getAttributeTexture:function(){return T.getAttributeTexture()},label:s,shapeGlobalIds:l.length>1?d:void 0}),v=Yc(n,a,t,{label:s}),p=e.labelAttachments&&Object.keys(e.labelAttachments).length>0?zc(n,null,t,{label:s}):null,b=new Uo(n,{shapes:l,layers:h,shapeGlobalIds:l.length>1?d:void 0}),y=ha(l,h),_=ke(y),x=(i=(function(w){function S(D,k,R){var E;J(this,S),E=le(this,S,[D,k,R]),A(E,"layerLifecycles",new Map),A(E,"layersNeedingRegeneration",new Set),A(E,"attrDescriptors",[]),E._pickingBuffer=k;var C=x.layerTextures.get(D);C||(C=new ua(D,_),x.layerTextures.set(D,C)),E.layerAttributeTexture=C;var L=x.textureRefCounts.get(D)||0;x.textureRefCounts.set(D,L+1),E.packedAttributeData=new Float32Array(_.floatsPerItem),h.forEach(function(M,N){if(M.lifecycle){var F={gl:D,renderer:{refresh:function(){return R.refresh()}},getUniformLocation:function(V){return D.getUniformLocation(E.normalProgram.program,V)},requestShaderRegeneration:function(){E.layersNeedingRegeneration.add(N)},requestRefresh:function(){R.refresh()}},P=M.lifecycle(F);E.layerLifecycles.set(N,P)}}),E.layerLifecycles.forEach(function(M){var N;(N=M.init)===null||N===void 0||N.call(M)});var I=new Map;return E.layerLifecycles.forEach(function(M,N){M.getAttributeData&&I.set(N,M)}),E.attrDescriptors=da(y,_,I),E}return ue(S,w),ee(S,[{key:"getDefinition",value:function(){var k=WebGL2RenderingContext,R=k.FLOAT,E=k.TRIANGLE_STRIP;return{VERTICES:4,VERTEX_SHADER_SOURCE:f.vertexShader,FRAGMENT_SHADER_SOURCE:f.fragmentShader,METHOD:E,UNIFORMS:f.uniforms,ATTRIBUTES:f.attributes,CONSTANT_ATTRIBUTES:[{name:"a_quadCorner",size:2,type:R}],CONSTANT_DATA:[[-1,-1],[1,-1],[-1,1],[1,1]]}}},{key:"maybeRegenerateShaders",value:function(){var k=this;if(this.layersNeedingRegeneration.size!==0){h=h.map(function(N,F){if(k.layersNeedingRegeneration.has(F)){var P=k.layerLifecycles.get(F);if(P!=null&&P.regenerate){var G=P.regenerate();return U(U({},G),{},{lifecycle:N.lifecycle})}}return N}),this.layersNeedingRegeneration.clear(),f=_o({shapes:l,layers:h,shapeGlobalIds:l.length>1?d:void 0,antialias:this.renderer.getSetting("antialiasNodes")});var R=this.normalProgram.gl,E=this.normalProgram,C=E.program,L=E.buffer,I=E.vertexShader,M=E.fragmentShader;R.deleteProgram(C),R.deleteBuffer(L),R.deleteShader(I),R.deleteShader(M),this.normalProgram=this.getProgramInfo("normal",R,f.vertexShader,f.fragmentShader,this._pickingBuffer)}}},{key:"getAttributeTexture",value:function(){return this.layerAttributeTexture}},{key:"uploadLayerTexture",value:function(){this.layerAttributeTexture.upload()}},{key:"process",value:function(k,R,E,C){var L=R*this.STRIDE;if(E.visibility==="hidden"){for(var I=L+this.STRIDE;L<I;L++)this.floats[L]=0;this.floats[R*this.STRIDE]=Mo;return}this.processVisibleItem(Dt(k),L,E,C)}},{key:"processVisibleItem",value:function(k,R,E,C){var L,I=this.floats,M=this.ints;if(I[R++]=C,M[R++]=k,I[R++]=(L=E.opacity)!==null&&L!==void 0?L:1,_.floatsPerItem!==0){var N=this.packedAttributeData;ca(this.attrDescriptors,E,N,E.color,this.layerLifecycles,0),this.layerAttributeTexture.updateAllAttributesAtRow(C,N)}}},{key:"setUniforms",value:function(k,R){var E=this,C=R.gl,L=R.uniformLocations;L.u_matrix&&C.uniformMatrix3fv(L.u_matrix,!1,k.matrix),L.u_sizeRatio&&C.uniform1f(L.u_sizeRatio,k.sizeRatio),L.u_correctionRatio&&C.uniform1f(L.u_correctionRatio,k.correctionRatio),L.u_pickingPadding&&C.uniform1f(L.u_pickingPadding,k.nodePickingPadding),L.u_cameraAngle&&C.uniform1f(L.u_cameraAngle,k.cameraAngle),L.u_nodeDataTexture&&C.uniform1i(L.u_nodeDataTexture,k.nodeDataTextureUnit),L.u_nodeDataTextureWidth&&C.uniform1i(L.u_nodeDataTextureWidth,k.nodeDataTextureWidth),L.u_layerAttributeTexture&&(this.layerAttributeTexture.bind(tt),C.uniform1i(L.u_layerAttributeTexture,tt)),L.u_layerAttributeTextureWidth&&C.uniform1i(L.u_layerAttributeTextureWidth,this.layerAttributeTexture.getTextureWidth()),L.u_layerAttributeTexelsPerNode&&C.uniform1i(L.u_layerAttributeTexelsPerNode,this.layerAttributeTexture.getTexelsPerItem()),l.forEach(function(I){I.uniforms.forEach(function(M){E.setTypedUniform(M,R)})}),h.forEach(function(I){I.uniforms.forEach(function(M){E.setTypedUniform(M,R)})})}},{key:"render",value:function(k,R,E){this.maybeRegenerateShaders(),pe(S,"render",this,3)([k,R,E])}},{key:"renderProgram",value:function(k,R){var E=R.gl,C=R.program;E.useProgram(C),R===this.normalProgram&&this.layerLifecycles.forEach(function(L){var I;(I=L.beforeRender)===null||I===void 0||I.call(L)}),pe(S,"renderProgram",this,3)([k,R])}},{key:"kill",value:function(){this.layerLifecycles.forEach(function(E){var C;(C=E.kill)===null||C===void 0||C.call(E)}),this.layerLifecycles.clear();var k=this.normalProgram.gl,R=(x.textureRefCounts.get(k)||1)-1;R<=0?(this.layerAttributeTexture.kill(),x.layerTextures.delete(k),x.textureRefCounts.delete(k)):x.textureRefCounts.set(k,R),pe(S,"kill",this,3)([])}}])})(ct),A(i,"layerTextures",new WeakMap),A(i,"textureRefCounts",new WeakMap),i),T=new x(n,null,t);return{nodeProgram:T,labelProgram:g,backdropProgram:m,labelBackgroundProgram:v,attachmentProgram:p,framePass:b,shapeSlug:c,shapeNameToIndex:l.length>1?u:void 0,shapeGlobalIds:l.length>1?d:void 0}}var nt=6;function pn(n){var a=n.offsets,t=n.specs,e=n.floatsPerItem,r=Object.keys(a);if(r.length===0||e===0)return{uniformDeclarations:"",uniformNames:[],vertexVaryingDeclarations:"",fragmentVaryingDeclarations:"",fetchCode:"",varyingAssignments:""};var i=`
uniform sampler2D u_edgeAttributeTexture;
uniform int u_edgeAttributeTextureWidth;
uniform int u_edgeAttributeTexelsPerEdge;`,o=["u_edgeAttributeTexture","u_edgeAttributeTextureWidth","u_edgeAttributeTexelsPerEdge"],s=r.map(function(f){var g=t[f].size===1?"float":"vec".concat(t[f].size);return"".concat(g," v_").concat(f,";")}),l=s.map(function(f){return"out ".concat(f)}).join(`
`),u=s.map(function(f){return"in ".concat(f)}).join(`
`),d=Mt(n,{varPrefix:"attr",baseTexelExpr:"edgeIdx * u_edgeAttributeTexelsPerEdge",textureWidthUniform:"u_edgeAttributeTextureWidth",textureSamplerUniform:"u_edgeAttributeTexture"}),c=d.fetchCode,h=d.varyingAssignments;return{uniformDeclarations:i,uniformNames:o,vertexVaryingDeclarations:l,fragmentVaryingDeclarations:u,fetchCode:c,varyingAssignments:h}}function sh(n){return`
float findSourceClampT_`.concat(n,`(vec2 source, float sourceSize, int sourceShapeId, float sourceRotateAlign, vec2 target, float margin) {
  float lo = 0.0, hi = 0.5;
  float nodeExtent = sourceSize * u_correctionRatio / u_sizeRatio * 2.0;
  float effectiveSize = 1.0 - u_correctionRatio / nodeExtent;

  // Counter-rotate the query point so viewport-aligned nodes (rotateAlign=0) are
  // clamped against their on-screen orientation; graph-aligned nodes skip it.
  float ca = u_cameraAngle * (1.0 - sourceRotateAlign);
  float rc = cos(ca), rs = sin(ca);
  mat2 rot = mat2(rc, -rs, rs, rc);

  for (int i = 0; i < 12; i++) {
    float mid = (lo + hi) * 0.5;
    vec2 pos = path_`).concat(n,`_position(mid, source, target);
    vec2 localPos = rot * ((pos - source) / nodeExtent);
    float sdf = querySDF(sourceShapeId, localPos, effectiveSize);
    if (sdf < 0.0) lo = mid;
    else hi = mid;
  }

  float pathLen = path_`).concat(n,`_length(source, target);
  float marginT = (margin * u_correctionRatio / u_sizeRatio) / pathLen;
  return (lo + hi) * 0.5 + marginT;
}
`)}function lh(n){return`
float findTargetClampT_`.concat(n,`(vec2 source, vec2 target, float targetSize, int targetShapeId, float targetRotateAlign, float margin) {
  float lo = 0.5, hi = 1.0;
  float nodeExtent = targetSize * u_correctionRatio / u_sizeRatio * 2.0;
  float effectiveSize = 1.0 - u_correctionRatio / nodeExtent;

  // See findSourceClampT_ for the rotation rationale.
  float ca = u_cameraAngle * (1.0 - targetRotateAlign);
  float rc = cos(ca), rs = sin(ca);
  mat2 rot = mat2(rc, -rs, rs, rc);

  for (int i = 0; i < 12; i++) {
    float mid = (lo + hi) * 0.5;
    vec2 pos = path_`).concat(n,`_position(mid, source, target);
    vec2 localPos = rot * ((pos - target) / nodeExtent);
    float sdf = querySDF(targetShapeId, localPos, effectiveSize);
    if (sdf < 0.0) hi = mid;
    else lo = mid;
  }

  float pathLen = path_`).concat(n,`_length(source, target);
  float marginT = (margin * u_correctionRatio / u_sizeRatio) / pathLen;
  return (lo + hi) * 0.5 - marginT;
}
`)}function Wo(n){return`
// Auto-generated numerical tangent (from position via finite differences)
vec2 path_`.concat(n,`_tangent(float t, vec2 source, vec2 target) {
  float epsilon = 0.001;
  float t1 = max(0.0, t - epsilon);
  float t2 = min(1.0, t + epsilon);
  vec2 p1 = path_`).concat(n,`_position(t1, source, target);
  vec2 p2 = path_`).concat(n,`_position(t2, source, target);
  return normalize(p2 - p1);
}

// Auto-generated normal (perpendicular to tangent)
vec2 path_`).concat(n,`_normal(float t, vec2 source, vec2 target) {
  vec2 tangent = path_`).concat(n,`_tangent(t, source, target);
  return vec2(-tangent.y, tangent.x);
}
`)}function uh(n){return`
// Auto-generated path length (samples position 16 times)
float path_`.concat(n,`_length(vec2 source, vec2 target) {
  float len = 0.0;
  vec2 prev = path_`).concat(n,`_position(0.0, source, target);
  for (int i = 1; i <= 16; i++) {
    float t = float(i) / 16.0;
    vec2 curr = path_`).concat(n,`_position(t, source, target);
    len += length(curr - prev);
    prev = curr;
  }
  return len;
}
`)}function dh(n){return`
// Auto-generated closest_t (coarse sample + ternary search)
float path_`.concat(n,`_closest_t(vec2 p, vec2 source, vec2 target) {
  // Coarse search: find best among 10 samples
  float bestT = 0.0;
  float bestDist = 1e10;
  for (int i = 0; i <= 10; i++) {
    float t = float(i) / 10.0;
    vec2 pos = path_`).concat(n,`_position(t, source, target);
    float d = length(p - pos);
    if (d < bestDist) {
      bestDist = d;
      bestT = t;
    }
  }

  // Refine with ternary search
  float lo = max(0.0, bestT - 0.1);
  float hi = min(1.0, bestT + 0.1);
  for (int i = 0; i < 10; i++) {
    float mid1 = lo + (hi - lo) / 3.0;
    float mid2 = hi - (hi - lo) / 3.0;
    float d1 = length(p - path_`).concat(n,`_position(mid1, source, target));
    float d2 = length(p - path_`).concat(n,`_position(mid2, source, target));
    if (d1 < d2) {
      hi = mid2;
    } else {
      lo = mid1;
    }
  }
  return (lo + hi) * 0.5;
}
`)}function ch(n){return`
// Auto-generated signed distance (via closest_t + normal)
float path_`.concat(n,`_distance(vec2 p, vec2 source, vec2 target) {
  float closestT = path_`).concat(n,`_closest_t(p, source, target);
  vec2 closest = path_`).concat(n,`_position(closestT, source, target);
  vec2 diff = p - closest;
  float dist = length(diff);
  if (dist < 0.0001) return 0.0;

  // Get normal at closest point
  vec2 normal = path_`).concat(n,`_normal(closestT, source, target);
  return dist * sign(dot(diff, normal));
}
`)}function hh(n){return`
// Auto-generated t_at_distance (binary search)
float path_`.concat(n,`_t_at_distance(float targetDist, vec2 source, vec2 target) {
  if (targetDist <= 0.0) return 0.0;

  float totalLen = path_`).concat(n,`_length(source, target);
  if (targetDist >= totalLen) return 1.0;

  // Binary search for t
  float lo = 0.0, hi = 1.0;
  for (int i = 0; i < 12; i++) {
    float mid = (lo + hi) * 0.5;

    // Compute arc length from 0 to mid
    float arcLen = 0.0;
    vec2 prev = path_`).concat(n,`_position(0.0, source, target);
    for (int j = 1; j <= 8; j++) {
      float t = mid * float(j) / 8.0;
      vec2 curr = path_`).concat(n,`_position(t, source, target);
      arcLen += length(curr - prev);
      prev = curr;
    }

    if (arcLen < targetDist) {
      lo = mid;
    } else {
      hi = mid;
    }
  }
  return (lo + hi) * 0.5;
}
`)}function aa(n,a){var t=new RegExp("\\b(float|vec[234]|void|int|bool)\\s+".concat(a,"\\s*\\("));return t.test(n)}function Ho(n,a){var t=[];return aa(a,"path_".concat(n,"_length"))||t.push(uh(n)),aa(a,"path_".concat(n,"_closest_t"))||t.push(dh(n)),aa(a,"path_".concat(n,"_distance"))||t.push(ch(n)),aa(a,"path_".concat(n,"_t_at_distance"))||t.push(hh(n)),t.length>0?`
// ============================================================================
// Auto-generated fallback functions (path only provided position)
// ============================================================================
`.concat(t.join(`
`)):""}function $o(n){var a,t,e,r=n.paths,i=n.layers,o=(a=n.extremities)!==null&&a!==void 0?a:[];if(r.length===0)throw new Error("At least one path is required in 'paths'");if(i.length===0)throw new Error("At least one layer is required in 'layers'");var s=(t=n.defaultHead)!==null&&t!==void 0?t:"none",l=(e=n.defaultTail)!==null&&e!==void 0?e:"none";return{paths:r,extremities:o,layers:i,path:r[0],layer:i[0],defaultHead:s,defaultTail:l}}var Vo=WebGL2RenderingContext,cn=Vo.FLOAT,Eo=Vo.UNSIGNED_BYTE;function fh(n,a,t){var e=new Set(["u_matrix","u_sizeRatio","u_correctionRatio","u_zoomRatio","u_pixelRatio","u_cameraAngle","u_minEdgeThickness","u_pickingPadding","u_nodeDataTexture","u_nodeDataTextureWidth","u_edgeDataTexture","u_edgeDataTextureWidth","u_edgeFrameTexture","u_edgeFrameTextureWidth","u_edgeAttributeTexture","u_edgeAttributeTextureWidth","u_edgeAttributeTexelsPerEdge"]),r=new Set(e);return n.forEach(function(i){return i.uniforms.forEach(function(o){return r.add(o.name)})}),a.forEach(function(i){return i.uniforms.forEach(function(o){return r.add(o.name)})}),t.forEach(function(i){return i.uniforms.forEach(function(o){return r.add(o.name)})}),Array.from(r)}function Tr(n){var a=new Set,t=[],e=z(n),r;try{for(e.s();!(r=e.n()).done;){var i=r.value;a.has(i.name)||(a.add(i.name),t.push("// Path: ".concat(i.name)),t.push(i.glsl),t.push(Wo(i.name)),t.push(Ho(i.name,i.glsl)))}}catch(o){e.e(o)}finally{e.f()}return t.join(`

`)}function gh(n){var a=[],t=z(n),e;try{for(t.s();!(e=t.n()).done;){var r=e.value;a.push("// Extremity: ".concat(r.name)),a.push(r.glsl)}}catch(i){t.e(i)}finally{t.f()}return a.join(`

`)}var ph=[{queryName:"queryPathPosition",pathFunc:"position",returnType:"vec2",params:"float t, vec2 source, vec2 target",args:"t, source, target"},{queryName:"queryPathTangent",pathFunc:"tangent",returnType:"vec2",params:"float t, vec2 source, vec2 target",args:"t, source, target"},{queryName:"queryPathNormal",pathFunc:"normal",returnType:"vec2",params:"float t, vec2 source, vec2 target",args:"t, source, target"},{queryName:"queryPathLength",pathFunc:"length",returnType:"float",params:"vec2 source, vec2 target",args:"source, target"},{queryName:"queryPathClosestT",pathFunc:"closest_t",returnType:"float",params:"vec2 p, vec2 source, vec2 target",args:"p, source, target"}];function vh(n,a){var t=a.queryName,e=a.pathFunc,r=a.returnType,i=a.params,o=a.args;if(n.length===1)return"".concat(r," ").concat(t,"(int pathId, ").concat(i,`) {
  return path_`).concat(n[0].name,"_").concat(e,"(").concat(o,`);
}`);var s=n.map(function(l,u){return"    case ".concat(u,": return path_").concat(l.name,"_").concat(e,"(").concat(o,");")}).join(`
`);return"".concat(r," ").concat(t,"(int pathId, ").concat(i,`) {
  switch (pathId) {
`).concat(s,`
    default: return path_`).concat(n[0].name,"_").concat(e,"(").concat(o,`);
  }
}`)}function Sr(n){return ph.map(function(a){return vh(n,a)}).join(`

`)}function mh(n){if(n.length===1)return`float queryExtremitySDF(int extremityId, vec2 uv, float lengthRatio, float widthRatio) {
  return extremity_`.concat(n[0].name,`(uv, lengthRatio, widthRatio);
}`);var a=n.map(function(t,e){return"    case ".concat(e,": return extremity_").concat(t.name,"(uv, lengthRatio, widthRatio);")}).join(`
`);return`float queryExtremitySDF(int extremityId, vec2 uv, float lengthRatio, float widthRatio) {
  switch (extremityId) {
`.concat(a,`
    default: return extremity_`).concat(n[0].name,`(uv, lengthRatio, widthRatio);
  }
}`)}function bh(n){var a=[],t=z(n),e;try{for(t.s();!(e=t.n()).done;){var r=e.value;a.push(sh(r.name)),a.push(lh(r.name))}}catch(s){t.e(s)}finally{t.f()}if(n.length===1)a.push(`
float queryFindSourceClampT(int pathId, vec2 source, float sourceSize, int sourceShapeId, float sourceRotateAlign, vec2 target, float margin) {
  return findSourceClampT_`.concat(n[0].name,`(source, sourceSize, sourceShapeId, sourceRotateAlign, target, margin);
}

float queryFindTargetClampT(int pathId, vec2 source, vec2 target, float targetSize, int targetShapeId, float targetRotateAlign, float margin) {
  return findTargetClampT_`).concat(n[0].name,`(source, target, targetSize, targetShapeId, targetRotateAlign, margin);
}`));else{var i=n.map(function(s,l){return"    case ".concat(l,": return findSourceClampT_").concat(s.name,"(source, sourceSize, sourceShapeId, sourceRotateAlign, target, margin);")}).join(`
`),o=n.map(function(s,l){return"    case ".concat(l,": return findTargetClampT_").concat(s.name,"(source, target, targetSize, targetShapeId, targetRotateAlign, margin);")}).join(`
`);a.push(`
float queryFindSourceClampT(int pathId, vec2 source, float sourceSize, int sourceShapeId, float sourceRotateAlign, vec2 target, float margin) {
  switch (pathId) {
`.concat(i,`
    default: return findSourceClampT_`).concat(n[0].name,`(source, sourceSize, sourceShapeId, sourceRotateAlign, target, margin);
  }
}

float queryFindTargetClampT(int pathId, vec2 source, vec2 target, float targetSize, int targetShapeId, float targetRotateAlign, float margin) {
  switch (pathId) {
`).concat(o,`
    default: return findTargetClampT_`).concat(n[0].name,`(source, target, targetSize, targetShapeId, targetRotateAlign, margin);
  }
}`))}return a.join(`

`)}function yh(n,a,t,e,r){var i=ke([].concat(q(n),q(t))),o=pn(i),s=Ut(e,r),l=Object.keys(s.offsets),u=function(w){var S=s.specs[w].size;return S===1?"float":"vec".concat(S)},d=l.map(function(T){return"".concat(u(T)," v_source_").concat(T,`;
`).concat(u(T)," v_target_").concat(T,";")}).join(`
`),c=Mt(s,{varPrefix:"srcNodeAttr",baseTexelExpr:"srcIdx * u_layerAttributeTexelsPerNode",textureWidthUniform:"u_layerAttributeTextureWidth",textureSamplerUniform:"u_layerAttributeTexture",outputPrefix:"v_source_"}),h=Mt(s,{varPrefix:"tgtNodeAttr",baseTexelExpr:"tgtIdx * u_layerAttributeTexelsPerNode",textureWidthUniform:"u_layerAttributeTextureWidth",textureSamplerUniform:"u_layerAttributeTexture",outputPrefix:"v_target_"}),f=l.map(function(T){return"".concat(u(T)," g_").concat(T,";")}).join(`
`),g=l.map(function(T){return"  g_".concat(T," = v_source_").concat(T,";")}).join(`
`),m=l.map(function(T){return"  g_".concat(T," = v_target_").concat(T,";")}).join(`
`),v=new Set,p=[],b=function(w){v.has(w.name)||(v.add(w.name),p.push("uniform ".concat(w.type," ").concat(w.name,";")))};n.forEach(function(T){return T.uniforms.forEach(b)}),a.forEach(function(T){return T.uniforms.forEach(b)});var y=a.map(function(T){return he(T.widthFactor)}).join(", "),_=Math.max.apply(Math,q(n.map(function(T){return T.minBodyLengthRatio||0}))),x=`#version 300 es

// Node and edge data textures
uniform sampler2D u_nodeDataTexture;
uniform int u_nodeDataTextureWidth;
uniform sampler2D u_edgeDataTexture;
uniform int u_edgeDataTextureWidth;

// Edge attribute texture (for path-specific attributes like curvature)
`.concat(o.uniformDeclarations,`

// Node attribute texture (for node shape attributes)
uniform sampler2D u_layerAttributeTexture;
uniform int u_layerAttributeTextureWidth;
uniform int u_layerAttributeTexelsPerNode;

// Render params needed for clamping
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_cameraAngle;
uniform float u_minEdgeThickness;

// Edge-frame texture dimensions, for scattering each point to its texel
uniform float u_frameTextureWidth;
uniform float u_frameTextureHeight;

// Custom path/extremity uniforms
`).concat(p.join(`
`),`

// Path attribute varyings \u2014 assigned so path functions can read them as globals
`).concat(o.vertexVaryingDeclarations,`

// Node size varyings \u2014 read by path functions like loop
out float v_sourceNodeSize;
out float v_targetNodeSize;

// Node shape attributes per endpoint, and the ones querySDF reads
`).concat(d,`
`).concat(f,`

// Scattered output written to the edge-frame texel: [tStart, tEnd, straightenFactor, pathLength]
out vec4 v_clamp;

// Extremity width factor array (needed for extremityScale computation)
const float EXTREMITY_WIDTH_FACTORS[`).concat(a.length,"] = float[](").concat(y,`);

// Node-data fetch helpers (geometry texel + rotation-flags texel)
`).concat($e,`
`).concat(dt,`

// Shape SDFs for node boundary clamping
`).concat(Tc(),`
`).concat(Sc(new Set(l)),`

// Path functions
`).concat(Tr(n),`
`).concat(Sr(n),`
`).concat(bh(n),`

void main() {
  // One point per edge-data row; the row index is the edge-frame texel target.
  int edgeIdx = gl_VertexID;
  int texel0Idx = edgeIdx * 2;
  int texel1Idx = edgeIdx * 2 + 1;
  ivec2 edgeTexCoord0 = ivec2(texel0Idx % u_edgeDataTextureWidth, texel0Idx / u_edgeDataTextureWidth);
  ivec2 edgeTexCoord1 = ivec2(texel1Idx % u_edgeDataTextureWidth, texel1Idx / u_edgeDataTextureWidth);
  vec4 edgeData0 = texelFetch(u_edgeDataTexture, edgeTexCoord0, 0);
  vec4 edgeData1 = texelFetch(u_edgeDataTexture, edgeTexCoord1, 0);

  int srcIdx = int(edgeData0.x);
  int tgtIdx = int(edgeData0.y);
  float a_thickness = edgeData0.z;
  float a_headLengthRatio = edgeData1.x;
  float a_tailLengthRatio = edgeData1.y;
  int pathId = int(edgeData1.z);
  int extremityPacked = int(edgeData1.w);
  int headId = extremityPacked >> 4;
  int tailId = extremityPacked & 15;

  // Fetch path/layer attributes and assign to path-function globals
`).concat(o.fetchCode,`
`).concat(o.varyingAssignments,`

  // Fetch node shape attributes for both endpoints
`).concat(c.fetchCode,`
`).concat(c.varyingAssignments,`
`).concat(h.fetchCode,`
`).concat(h.varyingAssignments,`

  // Fetch node geometry (texel 0) and rotation flags (texel 1).
  vec4 srcNodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, srcIdx);
  vec4 tgtNodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, tgtIdx);

  vec2 a_source = srcNodeData.xy;
  vec2 a_target = tgtNodeData.xy;
  float a_sourceSize = srcNodeData.z;
  float a_targetSize = tgtNodeData.z;
  float a_sourceShapeId = srcNodeData.w;
  float a_targetShapeId = tgtNodeData.w;
  // Per-node rotation alignment (0 = viewport, 1 = graph), for boundary clamping.
  float a_sourceRotateAlign = readNodeFlags(u_nodeDataTexture, u_nodeDataTextureWidth, srcIdx).r;
  float a_targetRotateAlign = readNodeFlags(u_nodeDataTexture, u_nodeDataTextureWidth, tgtIdx).r;

  v_sourceNodeSize = a_sourceSize;
  v_targetNodeSize = a_targetSize;

  float headLengthRatio = a_headLengthRatio;
  float tailLengthRatio = a_tailLengthRatio;
  float headWidthFactor = EXTREMITY_WIDTH_FACTORS[headId];
  float tailWidthFactor = EXTREMITY_WIDTH_FACTORS[tailId];
  float minBodyLengthRatio = `).concat(he(_),`;

  // Thickness in WebGL units (needed to compute clamping margin and extremity lengths)
  float pixelsThickness = max(a_thickness, u_minEdgeThickness * u_sizeRatio);
  float webGLThickness = pixelsThickness * u_correctionRatio / u_sizeRatio;

  // SDF clamping: find where the edge body meets the node boundaries. Always
  // searched (ungated) so labels get a true boundary clamp; the body re-applies
  // its extremity gating in-shader.
`).concat(g,`
  float tStart = queryFindSourceClampT(pathId, a_source, a_sourceSize, int(a_sourceShapeId), a_sourceRotateAlign, a_target, 0.0);
`).concat(m,`
  float tEnd = queryFindTargetClampT(pathId, a_source, a_target, a_targetSize, int(a_targetShapeId), a_targetRotateAlign, 0.0);

  // straightenFactor (frame .z) is consumed only by the body, which runs to the
  // node center when an extremity is absent. Derive the straightening math from
  // these gated clamps \u2014 not the ungated boundary ones above \u2014 so it matches the
  // geometry it drives. The ungated tStart/tEnd remain what labels read.
  float bodyTStart = tailLengthRatio > 0.0 ? tStart : 0.0;
  float bodyTEnd = headLengthRatio > 0.0 ? tEnd : 1.0;

  // Path length and zone boundaries (needed for straightening check)
  float pathLength = queryPathLength(pathId, a_source, a_target);
  float visibleLength = pathLength * (bodyTEnd - bodyTStart);

  float headLength = headLengthRatio * webGLThickness;
  float tailLength = tailLengthRatio * webGLThickness;
  float minBodyLength = minBodyLengthRatio * webGLThickness;

  float totalNeededLength = headLength + tailLength + minBodyLength;
  float extremityScale = 1.0;
  if (totalNeededLength > visibleLength && totalNeededLength > 0.0001) {
    extremityScale = visibleLength / totalNeededLength;
    headLength *= extremityScale;
    tailLength *= extremityScale;
  }

  float headLengthT = pathLength > 0.0001 ? headLength / pathLength : 0.0;
  float tailLengthT = pathLength > 0.0001 ? tailLength / pathLength : 0.0;

  float tTailEnd = bodyTStart + tailLengthT;
  float tHeadStart = bodyTEnd - headLengthT;
  if (tTailEnd > tHeadStart) {
    float mid = (bodyTStart + bodyTEnd) * 0.5;
    tTailEnd = mid;
    tHeadStart = mid;
  }

  // Straighten factor: blend toward straight line when path twists in extremity zones
  float straightenFactor = 0.0;
  {
    float maxDeviation = 0.0;
    if (tailLengthT > 0.0001) {
      vec2 tailTang = queryPathTangent(pathId, tTailEnd, a_source, a_target);
      vec2 tailChord = queryPathPosition(pathId, bodyTStart, a_source, a_target)
                     - queryPathPosition(pathId, tTailEnd, a_source, a_target);
      float tailChordLen = length(tailChord);
      if (tailChordLen > 0.0001) {
        maxDeviation = max(maxDeviation, 1.0 - dot(-tailTang, tailChord / tailChordLen));
      }
    }
    if (headLengthT > 0.0001) {
      vec2 headTang = queryPathTangent(pathId, tHeadStart, a_source, a_target);
      vec2 headChord = queryPathPosition(pathId, bodyTEnd, a_source, a_target)
                     - queryPathPosition(pathId, tHeadStart, a_source, a_target);
      float headChordLen = length(headChord);
      if (headChordLen > 0.0001) {
        maxDeviation = max(maxDeviation, 1.0 - dot(headTang, headChord / headChordLen));
      }
    }
    straightenFactor = smoothstep(0.035, 0.5, maxDeviation);
  }

  // When straightening, blend the ungated tStart/tEnd (the label-facing clamps)
  // toward straight-line clamp positions.
  if (straightenFactor > 0.001) {
    if (tailLengthRatio > 0.0) {
`).concat(g,`
      float srcExtent = a_sourceSize * u_correctionRatio / u_sizeRatio * 2.0;
      float srcEffective = 1.0 - u_correctionRatio / srcExtent;
      float srcCa = u_cameraAngle * (1.0 - a_sourceRotateAlign);
      mat2 srcRot = mat2(cos(srcCa), -sin(srcCa), sin(srcCa), cos(srcCa));
      float lo = 0.0, hi = 0.5;
      for (int i = 0; i < 12; i++) {
        float mid = (lo + hi) * 0.5;
        vec2 pos = mix(a_source, a_target, mid);
        vec2 localPos = srcRot * ((pos - a_source) / srcExtent);
        float sdf = querySDF(int(a_sourceShapeId), localPos, srcEffective);
        if (sdf < 0.0) lo = mid; else hi = mid;
      }
      tStart = mix(tStart, (lo + hi) * 0.5, straightenFactor);
    }
    if (headLengthRatio > 0.0) {
`).concat(m,`
      float tgtExtent = a_targetSize * u_correctionRatio / u_sizeRatio * 2.0;
      float tgtEffective = 1.0 - u_correctionRatio / tgtExtent;
      float tgtCa = u_cameraAngle * (1.0 - a_targetRotateAlign);
      mat2 tgtRot = mat2(cos(tgtCa), -sin(tgtCa), sin(tgtCa), cos(tgtCa));
      float lo = 0.5, hi = 1.0;
      for (int i = 0; i < 12; i++) {
        float mid = (lo + hi) * 0.5;
        vec2 pos = mix(a_source, a_target, mid);
        vec2 localPos = tgtRot * ((pos - a_target) / tgtExtent);
        float sdf = querySDF(int(a_targetShapeId), localPos, tgtEffective);
        if (sdf < 0.0) hi = mid; else lo = mid;
      }
      tEnd = mix(tEnd, (lo + hi) * 0.5, straightenFactor);
    }
  }

  v_clamp = vec4(tStart, tEnd, straightenFactor, pathLength);

  // Scatter this point to its edge's texel center in the frame texture.
  float x = mod(float(edgeIdx), u_frameTextureWidth);
  float y = floor(float(edgeIdx) / u_frameTextureWidth);
  vec2 ndc = (vec2(x, y) + 0.5) / vec2(u_frameTextureWidth, u_frameTextureHeight) * 2.0 - 1.0;
  gl_Position = vec4(ndc, 0.0, 1.0);
  gl_PointSize = 1.0;
}
`);return x}var ra=0,Ao=1,ia=2;function xh(n,a,t){var e=[];t&&(e.push([ra,0,-1],[ra,0,1]),e.push([ra,1,-1],[ra,1,1]));for(var r=0;r<=n;r++){var i=r/n;e.push([Ao,i,-1],[Ao,i,1])}return a&&(e.push([ia,0,-1],[ia,0,1]),e.push([ia,1,-1],[ia,1,1])),{data:e,attributes:[{name:"a_zone",size:1,type:cn},{name:"a_zoneT",size:1,type:cn},{name:"a_side",size:1,type:cn}],verticesPerEdge:e.length}}function _h(n,a,t,e){var r=ke([].concat(q(n),q(t))),i=pn(r),o=new Set(["u_matrix","u_sizeRatio","u_correctionRatio","u_zoomRatio","u_pixelRatio","u_cameraAngle","u_minEdgeThickness","u_pickingPadding","u_nodeDataTexture"]),s=new Set,l=[],u=function(p){!o.has(p.name)&&!s.has(p.name)&&(s.add(p.name),l.push("uniform ".concat(p.type," ").concat(p.name,";")))};n.forEach(function(v){return v.uniforms.forEach(u)}),a.forEach(function(v){return v.uniforms.forEach(u)}),t.forEach(function(v){return v.uniforms.forEach(u)});var d=e.map(function(v){var p=v.size===1?"float":"vec".concat(v.size);return"in ".concat(p," ").concat(v.name,";")}).join(`
`),c=a.map(function(v){return he(v.widthFactor)}).join(", "),h=Math.max.apply(Math,q(n.map(function(v){return v.minBodyLengthRatio||0}))),f=t.some(function(v){return v.needsNodeColors}),g=n.some(function(v){return v.needsNodeSize}),m=`#version 300 es

// Constant attributes (per vertex)
`.concat(d,`

// Per-edge attributes
// Edge data (source/target indices, thickness, extremity ratios, path/extremity IDs)
// is fetched from edge data texture via edge index
in float a_edgeIndex;   // Index into edge data texture
in vec4 a_color;        // Edge color
in vec4 a_id;           // Edge ID for picking
in float a_opacity;     // Edge opacity

// Standard uniforms
uniform mat3 u_matrix;
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_zoomRatio;
uniform float u_pixelRatio;
uniform float u_cameraAngle;
uniform float u_minEdgeThickness;
#ifdef PICKING_MODE
uniform float u_pickingPadding;
#endif
uniform sampler2D u_nodeDataTexture;
uniform int u_nodeDataTextureWidth;
uniform sampler2D u_edgeDataTexture;
uniform int u_edgeDataTextureWidth;
uniform sampler2D u_edgeFrameTexture;
uniform int u_edgeFrameTextureWidth;

// Edge path attribute texture uniforms
`).concat(i.uniformDeclarations,`

// Custom uniforms
`).concat(l.join(`
`),`

// Standard varyings
out vec4 v_color;
out float v_opacity;
out vec4 v_id;
out float v_thickness;       // Edge body thickness (in consistent units)
out float v_t;
out float v_tStart;
out float v_tEnd;
out float v_side;
out float v_antialiasingWidth;  // Anti-aliasing width (normalized: u_correctionRatio / thickness)
out vec2 v_source;
out vec2 v_target;
out float v_edgeLength;
`).concat(g?`
out float v_sourceNodeSize;  // Source node size (mirrored in labels/generator.ts as plain float)
out float v_targetNodeSize;  // Target node size (mirrored in labels/generator.ts as plain float)`:"",`
`).concat(f?`
out vec4 v_sourceColor;
out vec4 v_targetColor;`:"",`
// Zone varyings
out float v_zone;            // 0=tail, 1=body, 2=head
out float v_zoneT;           // Position within zone [0,1]
out float v_headLengthRatio; // Head length as ratio of thickness
out float v_tailLengthRatio; // Tail length as ratio of thickness
out float v_headWidthRatio;  // Head width factor
out float v_tailWidthRatio;  // Tail width factor

// Multi-path/extremity varyings
flat out int v_pathId;
flat out int v_headId;
flat out int v_tailId;

// Path/layer attribute varyings (fetched from edge attribute texture)
`).concat(i.vertexVaryingDeclarations,`

const float bias = 255.0 / 254.0;

// Width factor array for extremities (shared pool for head/tail)
const float EXTREMITY_WIDTH_FACTORS[`).concat(a.length,"] = float[](").concat(c,`);

// All path functions
`).concat(Tr(n),`

// Path selector functions
`).concat(Sr(n),`

// Node-data fetch helper (geometry texel of the two-texel node stride)
`).concat($e,`
`).concat(f?kc:"",`
// Per-edge clamp from the frame-pass (tStart, tEnd, straightenFactor, pathLength)
`).concat(Bt,`

void main() {
  // Fetch edge data from edge texture (2 texels per edge)
  // Texel 0: sourceNodeIndex, targetNodeIndex, thickness, reserved
  // Texel 1: headLengthRatio, tailLengthRatio, pathId, (headId << 4) | tailId
  int edgeIdx = int(a_edgeIndex);

  // Hidden edges are flagged with a negative row by EdgeProgram.process(). Push
  // the whole primitive outside the clip volume: every vertex lands at the same
  // out-of-range position, so it is fully clipped and rasterizes nothing \u2014
  // neither to the frame buffer nor to the picking buffer.
  if (edgeIdx < 0) {
    gl_Position = vec4(2.0, 0.0, 0.0, 1.0);
    v_color = vec4(0.0);
    v_id = vec4(0.0);
    return;
  }

  int texel0Idx = edgeIdx * 2;
  int texel1Idx = edgeIdx * 2 + 1;
  ivec2 edgeTexCoord0 = ivec2(texel0Idx % u_edgeDataTextureWidth, texel0Idx / u_edgeDataTextureWidth);
  ivec2 edgeTexCoord1 = ivec2(texel1Idx % u_edgeDataTextureWidth, texel1Idx / u_edgeDataTextureWidth);
  vec4 edgeData0 = texelFetch(u_edgeDataTexture, edgeTexCoord0, 0);
  vec4 edgeData1 = texelFetch(u_edgeDataTexture, edgeTexCoord1, 0);

  // Unpack edge data
  int srcIdx = int(edgeData0.x);
  int tgtIdx = int(edgeData0.y);
  float a_thickness = edgeData0.z;
  // edgeData0.w is now reserved (curvature moved to path attribute texture)
  float a_headLengthRatio = edgeData1.x;
  float a_tailLengthRatio = edgeData1.y;
  int pathId = int(edgeData1.z);
  int extremityPacked = int(edgeData1.w);
  int headId = extremityPacked >> 4;
  int tailId = extremityPacked & 15;

  // Fetch path/layer attributes from edge attribute texture
`).concat(i.fetchCode,`

  // Assign path/layer attribute varyings
`).concat(i.varyingAssignments,`

  // Fetch source and target node geometry (texel 0 of the two-texel node stride)
  vec4 srcNodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, srcIdx);
  vec4 tgtNodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, tgtIdx);

  vec2 a_source = srcNodeData.xy;
  vec2 a_target = tgtNodeData.xy;
`).concat(g?`
  // Assign node size varyings early (path functions like loops need them during clamping)
  v_sourceNodeSize = srcNodeData.z;
  v_targetNodeSize = tgtNodeData.z;`:"",`
`).concat(f?`
  v_sourceColor = readNodeColor(u_nodeDataTexture, u_nodeDataTextureWidth, srcIdx);
  v_targetColor = readNodeColor(u_nodeDataTexture, u_nodeDataTextureWidth, tgtIdx);`:"",`

  // Convert thickness to WebGL units
  float minThickness = u_minEdgeThickness;
  float pixelsThickness = max(a_thickness, minThickness * u_sizeRatio);
  float webGLThickness = pixelsThickness * u_correctionRatio / u_sizeRatio;

  // Extremity parameters from ID lookups (shared pool)
  float headLengthRatio = a_headLengthRatio;
  float tailLengthRatio = a_tailLengthRatio;
  float headWidthFactor = EXTREMITY_WIDTH_FACTORS[headId];
  float tailWidthFactor = EXTREMITY_WIDTH_FACTORS[tailId];
  float minBodyLengthRatio = `).concat(he(h),`;

  // Per-edge values from the frame-pass texture (read by edge index).
  // tStart/tEnd are the ungated boundary clamps: re-apply the body's extremity
  // gating here (no extremity \u2192 body runs to the node center, 0/1).
  vec4 frameClamp = readFrameTexel(u_edgeFrameTexture, u_edgeFrameTextureWidth, edgeIdx);
  float tStart           = a_tailLengthRatio > 0.0 ? frameClamp.x : 0.0;
  float tEnd             = a_headLengthRatio > 0.0 ? frameClamp.y : 1.0;
  float straightenFactor = frameClamp.z;
  float pathLength       = frameClamp.w;

  // Anti-aliasing width (~1 pixel, normalized by thickness)
  float antialiasingWidth = u_correctionRatio / webGLThickness;

  float visibleLength = pathLength * (tEnd - tStart);

  // Compute extremity lengths in world units
  float headLength = headLengthRatio * webGLThickness;
  float tailLength = tailLengthRatio * webGLThickness;
  float minBodyLength = minBodyLengthRatio * webGLThickness;

  // Handle short edges: scale down extremities if needed
  float totalNeededLength = headLength + tailLength + minBodyLength;
  float extremityScale = 1.0;
  if (totalNeededLength > visibleLength && totalNeededLength > 0.0001) {
    extremityScale = visibleLength / totalNeededLength;
    headLength *= extremityScale;
    tailLength *= extremityScale;
  }

  // Convert lengths to t-values
  float headLengthT = pathLength > 0.0001 ? headLength / pathLength : 0.0;
  float tailLengthT = pathLength > 0.0001 ? tailLength / pathLength : 0.0;

  // Zone boundaries in t-space
  float tTailEnd = tStart + tailLengthT;
  float tHeadStart = tEnd - headLengthT;

  // Ensure body has non-negative length
  if (tTailEnd > tHeadStart) {
    float mid = (tStart + tEnd) * 0.5;
    tTailEnd = mid;
    tHeadStart = mid;
  }

  // Convert to webGL units for geometry expansion
  float aaWidthWebGL = antialiasingWidth * webGLThickness;

  // Extra geometry width for picking padding (0 in visual mode)
  #ifdef PICKING_MODE
    float pickingPaddingWebGL = u_pickingPadding * u_correctionRatio;
  #else
    float pickingPaddingWebGL = 0.0;
  #endif

  // Straight-line direction and normal (for blending when straightenFactor > 0)
  vec2 straightDir = length(a_target - a_source) > 0.0001
    ? normalize(a_target - a_source) : vec2(1.0, 0.0);
  vec2 straightNormal = vec2(-straightDir.y, straightDir.x);

  // Zone-based vertex processing using path selectors
  vec2 position;
  vec2 normal;
  float t;
  float zone = a_zone;
  float zoneT = a_zoneT;
  float side = a_side;

  // Scaled extremity width factors (geometry must be at least as wide as body)
  float scaledTailWidth = max(tailWidthFactor * extremityScale, 1.0);
  float scaledHeadWidth = max(headWidthFactor * extremityScale, 1.0);

  if (zone < 0.5) {
    // TAIL ZONE: rectangular quad with scaled width
    vec2 tang = queryPathTangent(pathId, tTailEnd, a_source, a_target);
    normal = vec2(-tang.y, tang.x);
    vec2 centerPos = mix(queryPathPosition(pathId, tStart, a_source, a_target),
                         queryPathPosition(pathId, tTailEnd, a_source, a_target), zoneT);
    float halfWidth = webGLThickness * scaledTailWidth * 0.5 + aaWidthWebGL + pickingPaddingWebGL;
    position = centerPos + normal * side * halfWidth;
    t = mix(tStart, tTailEnd, zoneT);

  } else if (zone < 1.5) {
    // BODY ZONE: follows path curvature with width = 1.0
    t = mix(tTailEnd, tHeadStart, zoneT);
    normal = queryPathNormal(pathId, t, a_source, a_target);
    float halfWidth = webGLThickness * 0.5 + aaWidthWebGL + pickingPaddingWebGL;
    position = queryPathPosition(pathId, t, a_source, a_target) + normal * side * halfWidth;

  } else {
    // HEAD ZONE: rectangular quad with scaled width
    vec2 tang = queryPathTangent(pathId, tHeadStart, a_source, a_target);
    normal = vec2(-tang.y, tang.x);
    vec2 centerPos = mix(queryPathPosition(pathId, tHeadStart, a_source, a_target),
                         queryPathPosition(pathId, tEnd, a_source, a_target), zoneT);
    float halfWidth = webGLThickness * scaledHeadWidth * 0.5 + aaWidthWebGL + pickingPaddingWebGL;
    position = centerPos + normal * side * halfWidth;
    t = mix(tHeadStart, tEnd, zoneT);
  }

  // Blend toward straight line based on path twist in extremity zones
  if (straightenFactor > 0.001) {
    float zoneWidth = zone < 0.5 ? webGLThickness * scaledTailWidth * 0.5 + aaWidthWebGL + pickingPaddingWebGL :
                      zone < 1.5 ? webGLThickness * 0.5 + aaWidthWebGL + pickingPaddingWebGL :
                      webGLThickness * scaledHeadWidth * 0.5 + aaWidthWebGL + pickingPaddingWebGL;
    vec2 straightPos = mix(a_source, a_target, t) + straightNormal * side * zoneWidth;
    position = mix(position, straightPos, straightenFactor);
  }

  gl_Position = vec4((u_matrix * vec3(position, 1.0)).xy, 0.0, 1.0);

  // Pass varyings to fragment shader
  v_color = a_color;
  v_color.a *= bias;
  v_opacity = a_opacity;
  v_id = a_id;
  v_thickness = webGLThickness;
  v_t = t;
  v_tStart = tStart;
  v_tEnd = tEnd;
  v_side = side;
  v_antialiasingWidth = antialiasingWidth;
  v_source = a_source;
  v_target = a_target;
  v_edgeLength = pathLength;

  // Zone varyings
  v_zone = zone;
  v_zoneT = zoneT;
  v_headLengthRatio = headLengthRatio * extremityScale;
  v_tailLengthRatio = tailLengthRatio * extremityScale;
  // Scale extremity width proportionally with length when crushed
  v_headWidthRatio = headWidthFactor * extremityScale;
  v_tailWidthRatio = tailWidthFactor * extremityScale;

  // Multi-path varyings
  v_pathId = pathId;
  v_headId = headId;
  v_tailId = tailId;
}
`);return m}function Th(n,a,t,e){var r=ke([].concat(q(n),q(t))),i=pn(r),o=new Set(["u_matrix","u_sizeRatio","u_correctionRatio","u_zoomRatio","u_pixelRatio","u_cameraAngle","u_minEdgeThickness","u_pickingPadding"]),s=new Set,l=[],u=function(b){!o.has(b.name)&&!s.has(b.name)&&(s.add(b.name),l.push("uniform ".concat(b.type," ").concat(b.name,";")))};n.forEach(function(p){return p.uniforms.forEach(u)}),a.forEach(function(p){return p.uniforms.forEach(u)}),t.forEach(function(p){return p.uniforms.forEach(u)});var d=a.map(function(p){var b;return he((b=p.baseRatio)!==null&&b!==void 0?b:.5)}).join(", "),c=function(b){var y,_;return a.length>1?"EXTREMITY_BASE_RATIOS[".concat(b,"]"):he((y=(_=a[0])===null||_===void 0?void 0:_.baseRatio)!==null&&y!==void 0?y:.5)},h=a.some(function(p){return Oe(p.length)?!0:p.length>0}),f=t.some(function(p){return p.needsNodeColors}),g=n.some(function(p){return p.needsNodeSize}),m=t.map(function(p,b){return"  // Layer ".concat(b+1,": ").concat(p.name,`
  color = blendOver(color, layer_`).concat(p.name,"(context));")}).join(`

`),v=`#version 300 es
precision highp float;

// Standard varyings
in vec4 v_color;
in float v_opacity;
in vec4 v_id;
in float v_thickness;       // Edge body thickness
in float v_t;
in float v_tStart;
in float v_tEnd;
in float v_side;
in float v_antialiasingWidth;  // Anti-aliasing width (normalized: u_correctionRatio / thickness)
in vec2 v_source;
in vec2 v_target;
in float v_edgeLength;
`.concat(g?`
in float v_sourceNodeSize;   // Source node size (mirrored in labels/generator.ts as plain float)
in float v_targetNodeSize;   // Target node size (mirrored in labels/generator.ts as plain float)`:"",`
`).concat(f?`
in vec4 v_sourceColor;
in vec4 v_targetColor;`:"",`
// Zone varyings
in float v_zone;            // 0=tail, 1=body, 2=head
in float v_zoneT;           // Position within zone [0,1]
in float v_headLengthRatio; // Head length as ratio of thickness (scaled for short edges)
in float v_tailLengthRatio; // Tail length as ratio of thickness (scaled for short edges)
in float v_headWidthRatio;  // Head width factor
in float v_tailWidthRatio;  // Tail width factor

// Multi-path/extremity varyings
flat in int v_pathId;
flat in int v_headId;
flat in int v_tailId;

// Path/layer attribute varyings (from vertex shader texture fetch)
`).concat(i.fragmentVaryingDeclarations,`

// Standard uniforms (needed by some path types)
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_cameraAngle;
#ifdef PICKING_MODE
uniform float u_pickingPadding;
#endif

// Custom uniforms
`).concat(l.join(`
`),`

// Fragment output (single target - picking handled via separate pass)
out vec4 fragColor;

`).concat(a.length>1?`// Base ratio array for extremities (shared pool for head/tail)
const float EXTREMITY_BASE_RATIOS[`.concat(a.length,"] = float[](").concat(d,");"):"",`

// EdgeContext struct
struct EdgeContext {
  float t;                   // Position along path [0, 1]
  float sdf;                 // Signed distance from centerline
  vec2 position;             // World position
  vec2 tangent;              // Path tangent
  vec2 normal;               // Path normal
  float thickness;           // Edge thickness
  float aaWidth;             // Anti-aliasing width
  float edgeLength;          // Total path length
  float tStart;              // Clamped start t
  float tEnd;                // Clamped end t
  float distanceFromSource;  // Arc distance from source
  float distanceToTarget;    // Arc distance to target
};

EdgeContext context;

// Alpha "over" compositing for layer blending
vec4 blendOver(vec4 bg, vec4 fg) {
  float a = fg.a;
  return vec4(mix(bg.rgb, fg.rgb, a), bg.a + a * (1.0 - bg.a));
}

// All path functions
`).concat(Tr(n),`

// Path selector functions
`).concat(Sr(n),`

// All extremity functions
`).concat(gh(a),`

// Extremity SDF selector (shared pool for head/tail)
`).concat(mh(a),`

// Layer functions
`).concat(t.map(function(p){return p.glsl}).join(`

`),`

// Helper: Compute arc length using path selector
float computeArcLengthMulti(int pathId, float t0, float t1, vec2 source, vec2 target, int samples) {
  float arcLen = 0.0;
  vec2 prev = queryPathPosition(pathId, t0, source, target);
  for (int i = 1; i <= samples; i++) {
    float t = t0 + (t1 - t0) * float(i) / float(samples);
    vec2 curr = queryPathPosition(pathId, t, source, target);
    arcLen += length(curr - prev);
    prev = curr;
  }
  return arcLen;
}

void main() {
  // Compute normalized t within visible edge (0 = start, 1 = end)
  float tNorm = (v_t - v_tStart) / max(v_tEnd - v_tStart, 0.0001);

  // Edge body half-thickness
  float halfThickness = v_thickness * 0.5;

  // Convert normalized AA width to webGL units (~1 pixel)
  float aaWidthWebGL = v_antialiasingWidth * v_thickness;

  // Distance from centerline based on v_side interpolation
  float zoneWidthFactor = v_zone < 0.5 ? v_tailWidthRatio :
                          v_zone < 1.5 ? 1.0 :
                          v_headWidthRatio;
  // In PICKING_MODE, inflate halfGeometryWidth to match the inflated vertex geometry
  #ifdef PICKING_MODE
    float halfGeometryWidth = halfThickness * zoneWidthFactor + aaWidthWebGL + u_pickingPadding * aaWidthWebGL;
  #else
    float halfGeometryWidth = halfThickness * zoneWidthFactor + aaWidthWebGL;
  #endif
  float distFromCenter = abs(v_side) * halfGeometryWidth;

  // Populate EdgeContext (for layer functions)
  context.t = tNorm;
  context.sdf = distFromCenter - halfThickness;
  context.position = queryPathPosition(v_pathId, v_t, v_source, v_target);
  context.tangent = queryPathTangent(v_pathId, v_t, v_source, v_target);
  context.normal = vec2(-context.tangent.y, context.tangent.x);
  context.thickness = v_thickness;
  context.aaWidth = aaWidthWebGL;
  context.edgeLength = v_edgeLength;
  context.tStart = v_tStart;
  context.tEnd = v_tEnd;

  // Compute arc distances
  float visibleLength = v_edgeLength * (v_tEnd - v_tStart);
  float pathT = v_t;
  float pathTNorm = tNorm;
`).concat(n.every(function(p){return p.linearParameterization})?`  // All paths have linear parameterization: t maps directly to arc distance
  context.distanceFromSource = pathTNorm * visibleLength;
  context.distanceToTarget = (1.0 - pathTNorm) * visibleLength;`:n.every(function(p){return!p.linearParameterization})?`  // No paths have linear parameterization: use numerical integration
  context.distanceFromSource = computeArcLengthMulti(v_pathId, v_tStart, pathT, v_source, v_target, 16);
  context.distanceToTarget = computeArcLengthMulti(v_pathId, pathT, v_tEnd, v_source, v_target, 16);`:`  // Mixed parameterization: use analytical for linear paths, numerical for others
  if (`.concat(n.filter(function(p){return p.linearParameterization}).map(function(p){return"v_pathId == ".concat(n.indexOf(p))}).join(" || "),`) {
    context.distanceFromSource = pathTNorm * visibleLength;
    context.distanceToTarget = (1.0 - pathTNorm) * visibleLength;
  } else {
    context.distanceFromSource = computeArcLengthMulti(v_pathId, v_tStart, pathT, v_source, v_target, 16);
    context.distanceToTarget = computeArcLengthMulti(v_pathId, pathT, v_tEnd, v_source, v_target, 16);
  }`),`

  // Compute SDF based on zone using extremity selector (shared pool)
  float bodySDF = distFromCenter - halfThickness;
  float finalSDF;

`).concat(h?`  // Base ratios, from baseRatioLookup
  float headBaseRatio = `.concat(c("v_headId"),`;
  float tailBaseRatio = `).concat(c("v_tailId"),`;

  if (v_zone < 0.5) {
    // TAIL ZONE: v_zoneT goes 0 (tip) to 1 (base)
    vec2 uv = vec2((1.0 - v_zoneT) * v_tailLengthRatio, v_side * v_tailWidthRatio * 0.5);
    float tailSDF = queryExtremitySDF(v_tailId, uv, v_tailLengthRatio, v_tailWidthRatio) * v_thickness;

    // Apply union only near base (v_zoneT > 1 - baseRatio)
    if (v_zoneT > 1.0 - tailBaseRatio) {
      finalSDF = min(tailSDF, bodySDF);
    } else {
      finalSDF = tailSDF;
    }
  } else if (v_zone < 1.5) {
    // BODY ZONE: distance from centerline
    finalSDF = bodySDF;
  } else {
    // HEAD ZONE: v_zoneT goes 0 (base) to 1 (tip)
    vec2 uv = vec2(v_zoneT * v_headLengthRatio, v_side * v_headWidthRatio * 0.5);
    float headSDF = queryExtremitySDF(v_headId, uv, v_headLengthRatio, v_headWidthRatio) * v_thickness;

    // Apply union only near base (v_zoneT < baseRatio)
    if (v_zoneT < headBaseRatio) {
      finalSDF = min(headSDF, bodySDF);
    } else {
      finalSDF = headSDF;
    }
  }`):`  // No extremity draws tail/head geometry, so every vertex is body zone.
  finalSDF = bodySDF;`,`

  #ifdef PICKING_MODE
    // Picking pass: output edge ID for pixels within the picking area
    if (finalSDF > u_pickingPadding * aaWidthWebGL) discard;
    fragColor = v_id;
  #else
`).concat(e?`    // Visual pass: anti-aliased edge with layers, edge opacity applied once
    float alpha = smoothstep(aaWidthWebGL, -aaWidthWebGL, finalSDF) * v_opacity;`:`    // Visual pass: hard-edged (no anti-aliasing gradient) edge with layers, edge opacity applied once
    float alpha = (finalSDF < 0.0 ? 1.0 : 0.0) * v_opacity;`,`
    if (alpha < 0.01) discard;

    // Apply layers sequentially with "over" compositing
    vec4 color = vec4(0.0);

`).concat(m,`

    // Mix with transparent to fade both color AND alpha (pre-multiplied alpha for correct blending)
    fragColor = mix(vec4(0.0), color, alpha);
  #endif
}
`);return v}function Sh(n,a,t){var e=Oe(a.length)?!0:a.length>0,r=Oe(t.length)?!0:t.length>0;if(n.generateConstantData){var i=n.generateConstantData();return{data:i.data,attributes:i.attributes,verticesPerEdge:i.verticesPerEdge}}return xh(n.segments,e,r)}function wo(n){var a,t=$o(n),e=t.paths,r=t.extremities,i=t.layers,o=(a=n.antialias)!==null&&a!==void 0?a:!0,s=new Map,l=new Map,u=new Map,d=z(e),c;try{for(d.s();!(c=d.n()).done;){var h=c.value,f=z(r),g;try{for(f.s();!(g=f.n()).done;){var m=g.value,v=z(r),p;try{for(v.s();!(p=v.n()).done;){var b=p.value,y="".concat(h.name,":").concat(m.name,":").concat(b.name),_=Sh(h,m,b);s.set(y,_.verticesPerEdge),l.set(y,_.data);var x=z(_.attributes),T;try{for(x.s();!(T=x.n()).done;){var w=T.value;u.has(w.name)||u.set(w.name,w)}}catch(j){x.e(j)}finally{x.f()}}}catch(j){v.e(j)}finally{v.f()}}}catch(j){f.e(j)}finally{f.f()}}}catch(j){d.e(j)}finally{d.f()}var S=Array.from(u.values()),D={};S.forEach(function(j,K){D[j.name]=K});var k=0,R="",E=z(s),C;try{for(E.s();!(C=E.n()).done;){var L=re(C.value,2),I=L[0],M=L[1];M>k&&(k=M,R=I)}}catch(j){E.e(j)}finally{E.f()}var N=l.get(R)||[],F=R.split(":"),P=re(F,1),G=P[0],V=e.find(function(j){return j.name===G}),W=[];V!=null&&V.generateConstantData?W=V.generateConstantData().attributes:W=[{name:"a_zone"},{name:"a_zoneT"},{name:"a_side"}];var Z=N.map(function(j){var K=new Array(S.length).fill(0);return W.forEach(function(me,fe){var Se=D[me.name];Se!==void 0&&fe<j.length&&(K[Se]=j[fe])}),K});return{vertexShader:_h(e,r,i,S),fragmentShader:Th(e,r,i,o),uniforms:fh(e,r,i),attributes:Eh(),verticesPerEdge:k,constantData:Z,constantAttributes:S,vertexCountsPerCombination:s,constantDataPerCombination:l}}function Eh(n,a,t){return[{name:"a_edgeIndex",size:1,type:cn},{name:"a_color",size:4,type:Eo,normalized:!0},{name:"a_id",size:4,type:Eo,normalized:!0},{name:"a_opacity",size:1,type:cn}]}var Ah=`#version 300 es
precision highp float;

in vec4 v_clamp;

// RGBA32F target: stores (tStart, tEnd, straightenFactor, pathLength).
out vec4 fragColor;

void main() {
  fragColor = v_clamp;
}
`,wh=(function(){function n(a,t){J(this,n),A(this,"uniformLocations",{});var e=t.paths,r=t.extremities,i=t.layers,o=t.nodeShapes,s=t.nodeLayers;this.gl=a,this.hasAttributeData=ke([].concat(q(e),q(i))).floatsPerItem>0,this.hasNodeAttributeData=Object.keys(Ut(o,s).offsets).length>0,this.vertexShader=pr(a,yh(e,r,i,o,s)),this.fragmentShader=vr(a,Ah),this.program=mr(a,[this.vertexShader,this.fragmentShader]);var l=new Set;this.customUniforms=[];for(var u=0,d=[].concat(q(e),q(r));u<d.length;u++){var c=d[u],h=z(c.uniforms),f;try{for(h.s();!(f=h.n()).done;){var g=f.value;l.has(g.name)||(l.add(g.name),this.customUniforms.push(g))}}catch(y){h.e(y)}finally{h.f()}}var m=["u_sizeRatio","u_correctionRatio","u_cameraAngle","u_minEdgeThickness","u_nodeDataTexture","u_nodeDataTextureWidth","u_edgeDataTexture","u_edgeDataTextureWidth","u_edgeAttributeTexture","u_edgeAttributeTextureWidth","u_edgeAttributeTexelsPerEdge","u_layerAttributeTexture","u_layerAttributeTextureWidth","u_layerAttributeTexelsPerNode","u_frameTextureWidth","u_frameTextureHeight"].concat(q(this.customUniforms.map(function(y){return y.name}))),v=z(m),p;try{for(v.s();!(p=v.n()).done;){var b=p.value;this.uniformLocations[b]=a.getUniformLocation(this.program,b)}}catch(y){v.e(y)}finally{v.f()}this.vao=a.createVertexArray()}return ee(n,[{key:"run",value:function(t,e,r,i,o){if(r!==0){var s=this.gl,l=this.uniformLocations;s.useProgram(this.program),s.bindVertexArray(this.vao),l.u_sizeRatio&&s.uniform1f(l.u_sizeRatio,t.sizeRatio),l.u_correctionRatio&&s.uniform1f(l.u_correctionRatio,t.correctionRatio),l.u_cameraAngle&&s.uniform1f(l.u_cameraAngle,t.cameraAngle),l.u_minEdgeThickness&&s.uniform1f(l.u_minEdgeThickness,t.minEdgeThickness),l.u_nodeDataTexture&&s.uniform1i(l.u_nodeDataTexture,t.nodeDataTextureUnit),l.u_nodeDataTextureWidth&&s.uniform1i(l.u_nodeDataTextureWidth,t.nodeDataTextureWidth),l.u_edgeDataTexture&&s.uniform1i(l.u_edgeDataTexture,t.edgeDataTextureUnit),l.u_edgeDataTextureWidth&&s.uniform1i(l.u_edgeDataTextureWidth,t.edgeDataTextureWidth),l.u_frameTextureWidth&&s.uniform1f(l.u_frameTextureWidth,e.getTextureWidth()),l.u_frameTextureHeight&&s.uniform1f(l.u_frameTextureHeight,e.getTextureHeight()),this.hasAttributeData&&i&&(i.bind(nt),l.u_edgeAttributeTexture&&s.uniform1i(l.u_edgeAttributeTexture,nt),l.u_edgeAttributeTextureWidth&&s.uniform1i(l.u_edgeAttributeTextureWidth,i.getTextureWidth()),l.u_edgeAttributeTexelsPerEdge&&s.uniform1i(l.u_edgeAttributeTexelsPerEdge,i.getTexelsPerItem())),this.hasNodeAttributeData&&o&&(o.bind(tt),l.u_layerAttributeTexture&&s.uniform1i(l.u_layerAttributeTexture,tt),l.u_layerAttributeTextureWidth&&s.uniform1i(l.u_layerAttributeTextureWidth,o.getTextureWidth()),l.u_layerAttributeTexelsPerNode&&s.uniform1i(l.u_layerAttributeTexelsPerNode,o.getTexelsPerItem()));var u=z(this.customUniforms),d;try{for(u.s();!(d=u.n()).done;){var c=d.value;_r(s,this.uniformLocations[c.name],c)}}catch(h){u.e(h)}finally{u.f()}e.bindAsRenderTarget(),s.disable(s.BLEND),s.disable(s.DEPTH_TEST),s.drawArrays(s.POINTS,0,r),s.bindFramebuffer(s.FRAMEBUFFER,null),s.bindVertexArray(null)}}},{key:"kill",value:function(){var t=this.gl;t.deleteProgram(this.program),t.deleteShader(this.vertexShader),t.deleteShader(this.fragmentShader),t.deleteVertexArray(this.vao)}}])})();function un(n,a,t,e,r,i){if(n.length===1)return"".concat(e," ").concat(a,"(int pathId, ").concat(r,`) {
  return path_`).concat(n[0].name,"_").concat(t,"(").concat(i,`);
}`);var o=n.map(function(s,l){return"    case ".concat(l,": return path_").concat(s.name,"_").concat(t,"(").concat(i,");")}).join(`
`);return"".concat(e," ").concat(a,"(int pathId, ").concat(r,`) {
  switch (pathId) {
`).concat(o,`
    default: return path_`).concat(n[0].name,"_").concat(t,"(").concat(i,`);
  }
}`)}var Rh=`
vec3 computeEdgeLabelBodyBounds(
  float tStart, float tEnd, float pathLength,
  float webGLThickness, float headLengthRatio, float tailLengthRatio
) {
  float visibleLength = pathLength * (tEnd - tStart);

  float headLength = headLengthRatio * webGLThickness;
  float tailLength = tailLengthRatio * webGLThickness;
  float totalNeededLength = headLength + tailLength;
  if (totalNeededLength > visibleLength && totalNeededLength > 0.0001) {
    float extremityScale = visibleLength / totalNeededLength;
    headLength *= extremityScale;
    tailLength *= extremityScale;
  }

  float bodyStartDist = tStart * pathLength + tailLength;
  float bodyEndDist = tEnd * pathLength - headLength;
  return vec3(bodyStartDist, bodyEndDist, max(bodyEndDist - bodyStartDist, 0.0));
}
`;function Dh(n,a){var t=he(n),e=he(a);return`
float computeEdgeLabelAlpha(float bodyLength, float textWidthWebGL) {
  float ratio = textWidthWebGL > 0.0001 ? min(bodyLength / textWidthWebGL, 1.0) : 1.0;
  if (ratio < `.concat(t,`) return 0.0;
  if (ratio < `).concat(e,") return (ratio - ").concat(t,") / (").concat(e," - ").concat(t,`);
  return 1.0;
}
`)}var Lh=`
float computeEdgeLabelScreenDir(int pathId, float t, vec2 source, vec2 target, mat3 matrix) {
  vec2 tangent = queryPathTangent(pathId, t, source, target);
  return (matrix * vec3(tangent, 0.0)).x < 0.0 ? -1.0 : 1.0;
}
`,kh=`
float computeEdgeLabelPerpOffset(
  float positionMode,
  float halfThickness, float marginWebGL, float halfTextHeight,
  float readingSign, float screenDir
) {
  float magnitude = halfThickness + marginWebGL + halfTextHeight;
  if (positionMode == 1.0) return magnitude * readingSign;
  if (positionMode == 2.0) return -magnitude * readingSign;
  if (positionMode == 3.0) return magnitude * screenDir;
  return 0.0;
}
`;function jo(n){var a=n.paths,t=n.minVisibilityThreshold,e=n.fullVisibilityThreshold,r=a.some(function(s){return s.hasSharpCorners}),i=a.map(function(s){return"// --- Path: ".concat(s.name,` ---
`).concat(s.glsl,`

// Tangent/normal functions: analytical if provided, otherwise numerical
`).concat(s.analyticalTangentGlsl||Wo(s.name),`

// Auto-generated fallbacks for any missing path functions
`).concat(Ho(s.name,s.glsl),`

// Corner skip helpers (for paths with sharp corners like step/taxi)
`).concat(s.cornerSkipGlsl||"",`
`)}).join(`
`),o=r?`// Corner function selectors (only some paths have sharp corners)
vec2 queryGetCornerTs(int pathId, vec2 source, vec2 target) {
  switch (pathId) {
`.concat(a.map(function(s,l){return s.hasSharpCorners?"    case ".concat(l,": return path_").concat(s.name,"_getCornerTs(source, target);"):"    case ".concat(l,": return vec2(-1.0, -1.0); // No corners for ").concat(s.name)}).join(`
`),`
    default: return vec2(-1.0, -1.0);
  }
}

vec2 queryGetCornerConcavity(int pathId, vec2 source, vec2 target, float perpOffset) {
  switch (pathId) {
`).concat(a.map(function(s,l){return s.hasSharpCorners?"    case ".concat(l,": return path_").concat(s.name,"_getCornerConcavity(source, target, perpOffset);"):"    case ".concat(l,": return vec2(0.0, 0.0); // No corners for ").concat(s.name)}).join(`
`),`
    default: return vec2(0.0, 0.0);
  }
}`):"";return`
// ============================================================================
// Node data fetch (geometry texel) and per-edge clamp fetch (edge-frame texture)
// ============================================================================

`.concat($e,`
`).concat(Bt,`

// ============================================================================
// Path Functions (one block per path)
// ============================================================================

`).concat(i,`

// ============================================================================
// Path Query Selectors (dispatch by pathId)
// ============================================================================

`).concat(un(a,"queryPathPosition","position","vec2","float t, vec2 source, vec2 target","t, source, target"),`

`).concat(un(a,"queryPathTangent","tangent","vec2","float t, vec2 source, vec2 target","t, source, target"),`

`).concat(un(a,"queryPathNormal","normal","vec2","float t, vec2 source, vec2 target","t, source, target"),`

`).concat(un(a,"queryPathLength","length","float","vec2 source, vec2 target","source, target"),`

`).concat(un(a,"queryPathTAtDistance","t_at_distance","float","float dist, vec2 source, vec2 target","dist, source, target"),`

`).concat(o,`

// ============================================================================
// Shared helpers (body bounds, alpha ramp, screen direction, perpendicular offset)
// ============================================================================

`).concat(Rh,`
`).concat(Dh(t,e),`
`).concat(Lh,`
`).concat(kh,`
`)}var Ch=Me.fontSize,Ph=new Map,qo=24,Ro=(qo+1)*2;function Fh(n){var a=n.paths,t=n.fontSizeMode,e=n.headLengthRatio,r=n.tailLengthRatio,i=n.minVisibilityThreshold,o=n.fullVisibilityThreshold,s=n.keepUpright,l=t==="scaled",u=st(),d=ke([].concat(q(a),[u])),c=pn(d),h=`#version 300 es

// Per-instance attributes
in float a_edgeIndex;
in float a_edgeAttrIndex;
in float a_baseFontSize;
in float a_totalTextWidth;
in float a_positionMode;
in float a_margin;
in float a_padding;
in vec4 a_color;
in vec4 a_id;

// Per-vertex (constant) attribute: strip vertex index
in float a_vertexIndex;

uniform mat3 u_matrix;
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_pixelRatio;
uniform float u_cameraAngle;
uniform vec2 u_resolution;
uniform sampler2D u_nodeDataTexture;
uniform int u_nodeDataTextureWidth;
uniform sampler2D u_edgeDataTexture;
uniform int u_edgeDataTextureWidth;
uniform sampler2D u_edgeFrameTexture; // Per-edge clamp (tStart, tEnd, straightenFactor, pathLength)
uniform int u_edgeFrameTextureWidth;
`.concat(l?"uniform float u_zoomSizeRatio;":"",`

`).concat(c.uniformDeclarations,`

out vec4 v_color;
out vec4 v_id;
out float v_alphaModifier;

const float ATLAS_FONT_SIZE = `).concat(he(Ch),`;
const float HEAD_RATIO = `).concat(he(e),`;
const float TAIL_RATIO = `).concat(he(r),`;
const int RIBBON_SEGMENTS = `).concat(qo,`;

// Path attribute varyings (declared as plain locals since this shader has no FS inputs for them)
`).concat(c.vertexVaryingDeclarations.replace(/out /g,""),`

// Node size variables used by some path functions (self-loops, etc.)
float v_sourceNodeSize;
float v_targetNodeSize;

// Shared preamble: shape SDFs, path functions + selectors, clamp, helpers.
`).concat(jo({paths:a,minVisibilityThreshold:i,fullVisibilityThreshold:o}),`

void main() {
  int vIdx = int(a_vertexIndex);
  int pairIdx = vIdx / 2;
  int side = vIdx - pairIdx * 2; // 0 = left/bottom, 1 = right/top

  // --- Fetch edge data (2 texels per edge) ---
  int edgeIdx = int(a_edgeIndex);
  int texel0Idx = edgeIdx * 2;
  int texel1Idx = edgeIdx * 2 + 1;
  ivec2 e0 = ivec2(texel0Idx % u_edgeDataTextureWidth, texel0Idx / u_edgeDataTextureWidth);
  ivec2 e1 = ivec2(texel1Idx % u_edgeDataTextureWidth, texel1Idx / u_edgeDataTextureWidth);
  vec4 edgeData0 = texelFetch(u_edgeDataTexture, e0, 0);
  vec4 edgeData1 = texelFetch(u_edgeDataTexture, e1, 0);

  int srcIdx = int(edgeData0.x);
  int tgtIdx = int(edgeData0.y);
  float thickness = edgeData0.z;
  int pathId = int(edgeData1.z);

  // --- Fetch path attributes (curvature, etc.) ---
  {
    int edgeIdx = int(a_edgeAttrIndex);
`).concat(c.fetchCode,`
`).concat(c.varyingAssignments,`
  }

  // --- Fetch node data: geometry (texel 0) + rotation flags (texel 1) ---
  vec4 srcN = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, srcIdx);
  vec4 tgtN = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, tgtIdx);

  vec2 source = srcN.xy;
  vec2 target = tgtN.xy;
  float sourceSize = srcN.z;
  float targetSize = tgtN.z;
  v_sourceNodeSize = sourceSize;
  v_targetNodeSize = targetSize;

  // --- Pixel-to-graph conversion (fixed font mode) ---
  float matrixScaleX = length(vec2(u_matrix[0][0], u_matrix[1][0]));
  float pixelToGraph = 2.0 / (matrixScaleX * u_resolution.x);

  float webGLThickness = thickness * u_correctionRatio / u_sizeRatio;

  // --- Body bounds (shared with edge label shader) ---
  vec4 edgeClamp = readFrameTexel(u_edgeFrameTexture, u_edgeFrameTextureWidth, edgeIdx);
  vec3 bodyBounds = computeEdgeLabelBodyBounds(
    edgeClamp.x, edgeClamp.y, edgeClamp.w,
    webGLThickness, HEAD_RATIO, TAIL_RATIO
  );
  float bodyStartDist = bodyBounds.x;
  float bodyEndDist = bodyBounds.y;
  float bodyLength = bodyBounds.z;

  // --- Text dimensions ---
  float baseFontSize = a_baseFontSize;
  `).concat(l?`float fontScale = baseFontSize / ATLAS_FONT_SIZE * u_zoomSizeRatio;
  float textWidthWebGL = a_totalTextWidth * fontScale * u_correctionRatio / u_sizeRatio;
  float halfTextHeight = baseFontSize * 0.35 * u_zoomSizeRatio * u_correctionRatio / u_sizeRatio;
  float marginWebGL = a_margin * u_zoomSizeRatio * u_correctionRatio / u_sizeRatio;`:`float fontScale = baseFontSize / ATLAS_FONT_SIZE;
  float textWidthWebGL = a_totalTextWidth * fontScale * pixelToGraph;
  float halfTextHeight = baseFontSize * 0.35 * pixelToGraph;
  float marginWebGL = a_margin * pixelToGraph;`,`
  float paddingWebGL = a_padding * pixelToGraph;

  // --- Alpha modifier (shared with edge label shader) ---
  float alphaModifier = computeEdgeLabelAlpha(bodyLength, textWidthWebGL);
  if (alphaModifier <= 0.0 || textWidthWebGL <= 0.0) {
    gl_Position = vec4(2.0, 0.0, 0.0, 1.0);
    v_color = vec4(0.0);
    v_id = vec4(0.0);
    v_alphaModifier = 0.0;
    return;
  }

  // --- Perpendicular offset (shared with edge label shader) ---
  float bodyCenterDist = (bodyStartDist + bodyEndDist) * 0.5;
  float centerT = queryPathTAtDistance(pathId, bodyCenterDist, source, target);
  float screenDir = computeEdgeLabelScreenDir(pathId, centerT, source, target, u_matrix);
  float readingSign = `).concat(s?"screenDir":"1.0",`;
  float halfThickness = webGLThickness * 0.5;
  float perpOffset = computeEdgeLabelPerpOffset(
    a_positionMode, halfThickness, marginWebGL, halfTextHeight, readingSign, screenDir
  );

  // --- Ribbon span (clipped to body) ---
  float halfTextWebGL = textWidthWebGL * 0.5;
  float labelStartDist = max(bodyCenterDist - halfTextWebGL, bodyStartDist);
  float labelEndDist = min(bodyCenterDist + halfTextWebGL, bodyEndDist);

  // Sample centerline at this pair, then apply perpendicular offset.
  // The ribbon follows the centerline path (simple & robust); for curved edges
  // this closely matches the offset path the characters sit on.
  float u = float(pairIdx) / float(RIBBON_SEGMENTS);
  float arcDist = mix(labelStartDist, labelEndDist, u);
  float t = queryPathTAtDistance(pathId, arcDist, source, target);
  vec2 pos = queryPathPosition(pathId, t, source, target);
  vec2 tan = queryPathTangent(pathId, t, source, target);
  vec2 perp = vec2(-tan.y, tan.x);

  vec2 centerPos = pos + perp * perpOffset;

  float halfRibbon = halfTextHeight + paddingWebGL;
  float sideSign = side == 0 ? -1.0 : 1.0;
  vec2 ribbonPos = centerPos + perp * (sideSign * halfRibbon);

  vec3 clipPos = u_matrix * vec3(ribbonPos, 1.0);
  gl_Position = vec4(clipPos.xy, 0.0, 1.0);

  v_color = a_color;
  v_id = a_id;
  v_alphaModifier = alphaModifier;
}
`);return h}var Ih=`#version 300 es
precision highp float;

in vec4 v_color;
in vec4 v_id;
in float v_alphaModifier;

out vec4 fragColor;

void main() {
#ifdef PICKING_MODE
  if (v_alphaModifier <= 0.0) discard;
  fragColor = v_id;
#else
  float alpha = v_color.a * v_alphaModifier;
  if (alpha <= 0.0) discard;
  fragColor = vec4(v_color.rgb * alpha, alpha);
#endif
}
`;function Nh(n,a,t,e){var r=e.shaderConfig,i=r.paths,o=r.fontSizeMode;if(i.length===0)throw new Error("createEdgeLabelBackgroundProgram: shaderConfig must declare at least one path");var s=st(),l=ke([].concat(q(i),[s])),u=da([].concat(q(i),[s]),l),d=Fh(r),c=(function(h){function f(g,m,v){var p;return J(this,f),p=le(this,f,[g,m,v]),A(p,"totalCount",0),A(p,"bufferCapacity",0),A(p,"edgeAttributeTexture",null),p.edgeAttributeTexture=new ua(g,l),p.packedAttributeData=new Float32Array(l.floatsPerItem),p}return ue(f,h),ee(f,[{key:"getDefinition",value:function(){for(var m=WebGL2RenderingContext,v=m.FLOAT,p=m.UNSIGNED_BYTE,b=m.TRIANGLE_STRIP,y=[],_=0;_<Ro;_++)y.push([_]);var x=["u_matrix","u_sizeRatio","u_correctionRatio","u_pixelRatio","u_cameraAngle","u_resolution","u_nodeDataTexture","u_nodeDataTextureWidth","u_edgeDataTexture","u_edgeDataTextureWidth","u_edgeFrameTexture","u_edgeFrameTextureWidth"];return o==="scaled"&&x.push("u_zoomSizeRatio"),l.floatsPerItem>0&&x.push("u_edgeAttributeTexture","u_edgeAttributeTextureWidth","u_edgeAttributeTexelsPerEdge"),{VERTICES:Ro,VERTEX_SHADER_SOURCE:d,FRAGMENT_SHADER_SOURCE:Ih,METHOD:b,UNIFORMS:x,ATTRIBUTES:[{name:"a_edgeIndex",size:1,type:v},{name:"a_edgeAttrIndex",size:1,type:v},{name:"a_baseFontSize",size:1,type:v},{name:"a_totalTextWidth",size:1,type:v},{name:"a_positionMode",size:1,type:v},{name:"a_margin",size:1,type:v},{name:"a_padding",size:1,type:v},{name:"a_color",size:4,type:p,normalized:!0},{name:"a_id",size:4,type:p,normalized:!0}],CONSTANT_ATTRIBUTES:[{name:"a_vertexIndex",size:1,type:v}],CONSTANT_DATA:y}}},{key:"processEdgeLabelBackground",value:function(m,v,p){var b=0;if(this.edgeAttributeTexture&&l.floatsPerItem>0){b=this.edgeAttributeTexture.allocate(v);var y=this.packedAttributeData;ca(u,p.edgeAttributes,y,"",Ph,0),this.edgeAttributeTexture.updateAllAttributes(v,y)}var _=this.floats,x=this.ints,T=m*this.STRIDE;_[T++]=p.edgeIndex,_[T++]=b,_[T++]=p.baseFontSize,_[T++]=p.totalTextWidth,_[T++]=p.positionMode,_[T++]=p.margin,_[T++]=p.padding,_[T++]=p.color,x[T++]=p.id}},{key:"setUniforms",value:function(m,v){var p=v.gl,b=v.uniformLocations;if(p.uniformMatrix3fv(b.u_matrix,!1,m.matrix),p.uniform1f(b.u_sizeRatio,m.sizeRatio),p.uniform1f(b.u_correctionRatio,m.correctionRatio),p.uniform1f(b.u_pixelRatio,m.pixelRatio),p.uniform1f(b.u_cameraAngle,m.cameraAngle),p.uniform2f(b.u_resolution,m.width,m.height),b.u_nodeDataTexture!==void 0&&p.uniform1i(b.u_nodeDataTexture,m.nodeDataTextureUnit),b.u_nodeDataTextureWidth!==void 0&&p.uniform1i(b.u_nodeDataTextureWidth,m.nodeDataTextureWidth),b.u_edgeDataTexture!==void 0&&p.uniform1i(b.u_edgeDataTexture,m.edgeDataTextureUnit),b.u_edgeDataTextureWidth!==void 0&&p.uniform1i(b.u_edgeDataTextureWidth,m.edgeDataTextureWidth),b.u_edgeFrameTexture!==void 0&&p.uniform1i(b.u_edgeFrameTexture,m.edgeFrameTextureUnit),b.u_edgeFrameTextureWidth!==void 0&&p.uniform1i(b.u_edgeFrameTextureWidth,m.edgeFrameTextureWidth),o==="scaled"&&b.u_zoomSizeRatio!==void 0){var y=this.renderer.getSetting("zoomToSizeRatioFunction");p.uniform1f(b.u_zoomSizeRatio,1/y(m.zoomRatio))}this.edgeAttributeTexture&&l.floatsPerItem>0&&b.u_edgeAttributeTexture!==void 0&&(this.edgeAttributeTexture.bind(nt),p.uniform1i(b.u_edgeAttributeTexture,nt),p.uniform1i(b.u_edgeAttributeTextureWidth,this.edgeAttributeTexture.getTextureWidth()),p.uniform1i(b.u_edgeAttributeTexelsPerEdge,this.edgeAttributeTexture.getTexelsPerItem()))}},{key:"renderProgram",value:function(m,v){this.edgeAttributeTexture&&l.floatsPerItem>0&&this.edgeAttributeTexture.upload(),pe(f,"renderProgram",this,3)([m,v])}},{key:"kill",value:function(){this.edgeAttributeTexture&&(this.edgeAttributeTexture.kill(),this.edgeAttributeTexture=null),pe(f,"kill",this,3)([])}},{key:"drawWebGL",value:function(m,v){var p=v.gl;this.totalCount!==0&&p.drawArraysInstanced(p.TRIANGLE_STRIP,0,this.VERTICES,this.totalCount)}},{key:"reallocate",value:function(m){this.totalCount=m,m>this.bufferCapacity&&(this.bufferCapacity=Math.max(m,Math.ceil(this.bufferCapacity*1.5)||10),pe(f,"reallocate",this,3)([this.bufferCapacity]))}}])})(ct);return new c(n,a,t)}function Xo(n){var a,t,e,r,i,o;return{paths:n.paths,headLengthRatio:(a=n.headLengthRatio)!==null&&a!==void 0?a:0,tailLengthRatio:(t=n.tailLengthRatio)!==null&&t!==void 0?t:0,fontSizeMode:(e=n.fontSizeMode)!==null&&e!==void 0?e:"fixed",minVisibilityThreshold:(r=n.minVisibilityThreshold)!==null&&r!==void 0?r:.7,fullVisibilityThreshold:(i=n.fullVisibilityThreshold)!==null&&i!==void 0?i:.8,keepUpright:(o=n.keepUpright)!==null&&o!==void 0?o:!0}}var Mh=Me.fontSize,Gh=17/64;function zh(n){var a=n.paths,t=n.hasBorder,e=t===void 0?!1:t,r=n.fontSizeMode,i=r===void 0?"fixed":r,o=n.minVisibilityThreshold,s=o===void 0?.5:o,l=n.fullVisibilityThreshold,u=l===void 0?.6:l,d=n.keepUpright,c=d===void 0?!0:d,h=i==="scaled",f=a.some(function(b){return b.hasSharpCorners}),g=st(),m=ke([].concat(q(a),[g])),v=pn(m),p=`#version 300 es

// ============================================================================
// Attributes - Per Character (Instanced)
// ============================================================================

// Edge geometry: indices for texture lookup
// Edge data (source/target node indices, thickness, head/tail ratios) is fetched from edge data texture
// Edge path attributes (curvature, etc.) are fetched from edge attribute texture
in float a_edgeIndex;       // Index into edge data texture
in float a_edgeAttrIndex;   // Index into edge attribute texture (for curvature, etc.)
in float a_baseFontSize;    // Base font size in pixels (per-label)

// Character metrics (in glyph units = atlas font size pixels)
in vec4 a_charMetrics;      // (charTextOffset, charAdvance, totalTextWidth, positionMode)
in vec4 a_charDims;         // (charSize.x, charSize.y, charOffset.x, charOffset.y)

// Atlas texture coordinates
in vec4 a_texCoords;        // (x, y, width, height) in atlas pixels

// Label parameters
in vec2 a_labelParams;      // (margin, unused)

// Appearance
in vec4 a_color;            // Character color (RGBA, normalized)
`.concat(e?"in vec4 a_borderColor;      // Border color (RGBA, normalized)":"",`

// ============================================================================
// Attributes - Per Vertex (Constant)
// ============================================================================

in vec2 a_quadCorner;       // Quad corner: (0,0), (1,0), (0,1), (1,1)

// ============================================================================
// Uniforms
// ============================================================================

uniform mat3 u_matrix;
uniform float u_sizeRatio;
uniform float u_correctionRatio;
uniform float u_pixelRatio;
uniform float u_cameraAngle;    // Required by node shape SDFs
// u_sdfBufferPixels kept for ABI compatibility but unused in shader
uniform float u_sdfBufferPixels;
uniform vec2 u_resolution;
uniform vec2 u_atlasSize;
uniform sampler2D u_nodeDataTexture; // Shared texture with node position/size/shape data
uniform int u_nodeDataTextureWidth;  // Width of 2D node data texture for coordinate calculation
uniform sampler2D u_edgeDataTexture; // Shared texture with edge data
uniform int u_edgeDataTextureWidth;  // Width of 2D edge data texture for coordinate calculation
uniform sampler2D u_edgeFrameTexture; // Per-edge clamp (tStart, tEnd, straightenFactor, pathLength)
uniform int u_edgeFrameTextureWidth;
`).concat(h?"uniform float u_zoomSizeRatio;  // Zoom-based size ratio from zoomToSizeRatioFunction":"",`

// Edge path attribute texture uniforms (for curvature and other path attributes)
`).concat(v.uniformDeclarations,`

// ============================================================================
// Varyings
// ============================================================================

out vec2 v_texCoord;
out vec4 v_color;
`).concat(e?"out vec4 v_borderColor;":"",`
out float v_edgeFade;  // 0 = fully visible, 1 = fully faded (outside body)
out float v_alphaModifier;  // 0-1 based on label visibility ratio
out float v_fontScale;  // Ratio of rendered font size to atlas font size
`).concat(e?"out float v_positionMode;  // Position mode for conditional border (0=over needs border)":"",`

// ============================================================================
// Constants
// ============================================================================

const float bias = 255.0 / 254.0;
const float FADE_WIDTH_PIXELS = 15.0;  // Width of fade gradient in pixels
const float ATLAS_FONT_SIZE = `).concat(he(Mh),`;  // Base font size used in SDF atlas
const float VERTICAL_CENTER_RATIO = `).concat(he(Gh),`;  // Baseline to visual center ratio

// ============================================================================
// Path Attribute Variables (set in main, used by path functions)
// ============================================================================
// Path attributes are fetched from the edge attribute texture and stored in
// variables with v_ prefix (e.g., v_curvature) for path functions to access.
`).concat(v.vertexVaryingDeclarations.replace(/out /g,""),`

// Node size variables (set in main, used by some path functions like loops).
// These mirror the v_sourceNodeSize / v_targetNodeSize varyings in generator.ts,
// but are plain floats here since the label shader is vertex-only.
float v_sourceNodeSize;
float v_targetNodeSize;

// Shared preamble: shape SDFs, path functions + selectors, clamp, helpers.
`).concat(jo({paths:a,minVisibilityThreshold:s,fullVisibilityThreshold:u}),`

// ============================================================================
// Main
// ============================================================================

void main() {
  // -------------------------------------------------------------------------
  // Fetch edge data from edge texture (2 texels per edge)
  // -------------------------------------------------------------------------
  // Texel 0: sourceNodeIndex, targetNodeIndex, thickness, reserved
  // Texel 1: headLengthRatio, tailLengthRatio, pathId, extremityIds
  int edgeIdx = int(a_edgeIndex);
  int texel0Idx = edgeIdx * 2;
  int texel1Idx = edgeIdx * 2 + 1;
  ivec2 edgeTexCoord0 = ivec2(texel0Idx % u_edgeDataTextureWidth, texel0Idx / u_edgeDataTextureWidth);
  ivec2 edgeTexCoord1 = ivec2(texel1Idx % u_edgeDataTextureWidth, texel1Idx / u_edgeDataTextureWidth);
  vec4 edgeData0 = texelFetch(u_edgeDataTexture, edgeTexCoord0, 0);
  vec4 edgeData1 = texelFetch(u_edgeDataTexture, edgeTexCoord1, 0);

  // Unpack edge data
  int srcIdx = int(edgeData0.x);
  int tgtIdx = int(edgeData0.y);
  float thickness = edgeData0.z;
  // edgeData0.w is reserved
  float headLengthRatio = edgeData1.x;
  float tailLengthRatio = edgeData1.y;
  int pathId = int(edgeData1.z);  // Path type for multi-path support
  float baseFontSize = a_baseFontSize;

  // -------------------------------------------------------------------------
  // Fetch path attributes from edge attribute texture
  // -------------------------------------------------------------------------
  // Note: The fetch code uses 'edgeIdx' variable, so we set it to the attribute texture index
  {
    int edgeIdx = int(a_edgeAttrIndex);  // Use attribute texture index for path attributes
`).concat(v.fetchCode,`
`).concat(v.varyingAssignments,`
  }

  // -------------------------------------------------------------------------
  // Fetch node data from node texture (geometry texel + rotation-flags texel)
  // -------------------------------------------------------------------------
  vec4 srcNodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, srcIdx);
  vec4 tgtNodeData = readNodeData(u_nodeDataTexture, u_nodeDataTextureWidth, tgtIdx);

  vec2 source = srcNodeData.xy;
  vec2 target = tgtNodeData.xy;
  float sourceSize = srcNodeData.z;
  float targetSize = tgtNodeData.z;
  v_sourceNodeSize = sourceSize;
  v_targetNodeSize = targetSize;
  float charTextOffset = a_charMetrics.x;
  float charAdvance = a_charMetrics.y;
  float totalTextWidth = a_charMetrics.z;
  float positionMode = a_charMetrics.w;
  vec2 charSize = a_charDims.xy;
  vec2 charOffset = a_charDims.zw;
  float margin = a_labelParams.x;

  // -------------------------------------------------------------------------
  // Compute pixel-to-graph conversion (for fixed font size mode)
  // -------------------------------------------------------------------------
  // This converts screen pixels to graph units such that N pixels on screen
  // becomes N pixels regardless of zoom level.
  // matrixScaleX is how much the matrix scales graph units to clip space
  float matrixScaleX = length(vec2(u_matrix[0][0], u_matrix[1][0]));
  float pixelToGraph = 2.0 / (matrixScaleX * u_resolution.x);

  // -------------------------------------------------------------------------
  // Step 1: Convert thickness to WebGL units
  // -------------------------------------------------------------------------
  float webGLThickness = thickness * u_correctionRatio / u_sizeRatio;

  // -------------------------------------------------------------------------
  // Step 2: Compute body bounds (truncated at node boundaries + extremities)
  // -------------------------------------------------------------------------
  vec4 edgeClamp = readFrameTexel(u_edgeFrameTexture, u_edgeFrameTextureWidth, edgeIdx);
  vec3 bodyBounds = computeEdgeLabelBodyBounds(
    edgeClamp.x, edgeClamp.y, edgeClamp.w,
    webGLThickness, headLengthRatio, tailLengthRatio
  );
  float bodyStartDist = bodyBounds.x;
  float bodyEndDist = bodyBounds.y;
  float bodyLength = bodyBounds.z;

  // -------------------------------------------------------------------------
  // Step 3: Compute font scale and text dimensions
  // -------------------------------------------------------------------------
  // Font size modes:
  // - "fixed": Constant pixel size regardless of zoom, using pixelToGraph conversion
  // - "scaled": Scales with zoom using zoomToSizeRatioFunction
  `).concat(h?`// Scaled mode: font scales with zoom
  float fontScale = baseFontSize / ATLAS_FONT_SIZE * u_zoomSizeRatio;
  // Convert glyph-unit metrics to WebGL units (scales with zoom)
  float textWidthWebGL = totalTextWidth * fontScale * u_correctionRatio / u_sizeRatio;
  float charOffsetWebGL = charTextOffset * fontScale * u_correctionRatio / u_sizeRatio;
  float charAdvanceWebGL = charAdvance * fontScale * u_correctionRatio / u_sizeRatio;`:`// Fixed mode: font stays constant in screen pixels
  float fontScale = baseFontSize / ATLAS_FONT_SIZE;
  // Convert glyph-unit metrics to graph units using pixelToGraph (zoom-independent)
  float textWidthWebGL = totalTextWidth * fontScale * pixelToGraph;
  float charOffsetWebGL = charTextOffset * fontScale * pixelToGraph;
  float charAdvanceWebGL = charAdvance * fontScale * pixelToGraph;`,`

  // Font scale varying for fragment shader gamma scaling.
  // Ratio of rendered font size to atlas font size \u2014 used to tighten the
  // anti-aliasing band for large labels so they stay sharp.
  v_fontScale = fontScale;

  // -------------------------------------------------------------------------
  // Step 4: Alpha modifier from how much of the label fits in the body
  // -------------------------------------------------------------------------
  float alphaModifier = computeEdgeLabelAlpha(bodyLength, textWidthWebGL);

  // -------------------------------------------------------------------------
  // Step 5: Compute character center offset (truncation check moved to after curvature adjustment)
  // -------------------------------------------------------------------------
  // Body center in arc distance
  float bodyCenterDist = (bodyStartDist + bodyEndDist) * 0.5;

  float centerT = queryPathTAtDistance(pathId, bodyCenterDist, source, target);
  float screenDir = computeEdgeLabelScreenDir(pathId, centerT, source, target, u_matrix);

  // Reversed labels lay their characters out from target to source
  float readingSign = `).concat(c?"screenDir":"1.0",`;

  // Character center position relative to label center (on centerline, before curvature adjustment)
  float charCenterOffset = readingSign * (charOffsetWebGL + charAdvanceWebGL * 0.5 - textWidthWebGL * 0.5);

  // -------------------------------------------------------------------------
  // Step 6: Compute perpendicular offset based on position mode
  // -------------------------------------------------------------------------
  // Position modes: 0=over, 1=above, 2=below, 3=auto
  // Needed early for curvature-adaptive character spacing in Step 7
  float halfThickness = webGLThickness * 0.5;
  `).concat(h?`// Scaled mode: margin and text height scale with zoom (same factor as font)
  float marginWebGL = margin * u_zoomSizeRatio * u_correctionRatio / u_sizeRatio;
  float halfTextHeight = baseFontSize * 0.35 * u_zoomSizeRatio * u_correctionRatio / u_sizeRatio;`:`// Fixed mode: margin and text height stay constant in screen pixels
  float marginWebGL = margin * pixelToGraph;
  float halfTextHeight = baseFontSize * 0.35 * pixelToGraph;`,`
  float perpOffset = computeEdgeLabelPerpOffset(
    positionMode, halfThickness, marginWebGL, halfTextHeight, readingSign, screenDir
  );

  // -------------------------------------------------------------------------
  // Step 7: Position character on path using offset path traversal
  // -------------------------------------------------------------------------
  // For "over" mode (perpOffset = 0), use simple centerline placement
  // For above/below modes, walk along the offset path to find correct position
  float charT;

  if (perpOffset == 0.0) {
    // Simple case: place on centerline
    float charArcDist = bodyCenterDist + charCenterOffset;
    charT = queryPathTAtDistance(pathId, charArcDist, source, target);
  } else {
    // Offset path traversal: walk along the offset curve to find character position
    // This ensures even character spacing regardless of curvature

    `).concat(f?`// -----------------------------------------------------------------------
    // Corner skip setup for step/taxi edges with above/below labels
    // -----------------------------------------------------------------------
    // At concave corners (inner side of the bend), characters would bunch up
    // because the offset path has near-zero arc length. We detect corner
    // crossings during the offset path traversal and add skip distance.

    // Get corner t values and concavity
    vec2 cornerTs = queryGetCornerTs(pathId, source, target);
    vec2 concavity = queryGetCornerConcavity(pathId, source, target, perpOffset);

    // Skip distance in graph units, proportional to on-screen font size
    // For fixed mode: use pixelToGraph so gap stays constant regardless of zoom
    // For scaled mode: use the same conversion as text width
    `.concat(h?"float skipDistGraph = STEP_INNER_CORNER_SKIP_FACTOR * baseFontSize * u_zoomSizeRatio * u_correctionRatio / u_sizeRatio;":"float skipDistGraph = STEP_INNER_CORNER_SKIP_FACTOR * baseFontSize * pixelToGraph;",`

    // Corner t values for detecting crossings during traversal
    float corner1T = cornerTs.x;
    float corner2T = cornerTs.y;
    bool corner1IsConcave = concavity.x > 0.5;
    bool corner2IsConcave = concavity.y > 0.5;`):"",`

    // Target distance along offset path from center
    float targetOffsetDist = abs(charCenterOffset);

    // Handle center character (charCenterOffset \u2248 0) - no search needed
    if (targetOffsetDist < 0.0001) {
      charT = centerT;
    } else {
      vec2 centerPos = queryPathPosition(pathId, centerT, source, target);
      vec2 centerNormal = queryPathNormal(pathId, centerT, source, target);
      vec2 offsetCenter = centerPos + centerNormal * perpOffset;

      float searchDir = charCenterOffset > 0.0 ? 1.0 : -1.0;

      // Search bounds (t values for body start and end)
      float tBodyStart = queryPathTAtDistance(pathId, bodyStartDist, source, target);
      float tBodyEnd = queryPathTAtDistance(pathId, bodyEndDist, source, target);

      // Walk along offset path to find character position
      float accumDist = 0.0;
      vec2 prevOffsetPos = offsetCenter;
      float prevT = centerT;
      float foundT = centerT;

      // Search range depends on direction
      float tSearchEnd = searchDir > 0.0 ? tBodyEnd : tBodyStart;

      `).concat(f?`// Track which concave corners we've crossed to add skip distance
      bool crossedCorner1 = false;
      bool crossedCorner2 = false;
      float effectiveTargetDist = targetOffsetDist;`:"",`

      const int STEPS = 32;
      for (int i = 1; i <= STEPS; i++) {
        // Step along centerline t, from center toward target
        float stepT = centerT + searchDir * float(i) * abs(tSearchEnd - centerT) / float(STEPS);

        `).concat(f?`// Check for concave corner crossings and add skip distance
        // Corner 1 crossing check
        if (corner1IsConcave && !crossedCorner1) {
          bool crossingCorner1 = (searchDir > 0.0)
            ? (prevT < corner1T && stepT >= corner1T)
            : (prevT > corner1T && stepT <= corner1T);
          if (crossingCorner1) {
            crossedCorner1 = true;
            effectiveTargetDist += skipDistGraph;
          }
        }

        // Corner 2 crossing check
        if (corner2IsConcave && !crossedCorner2) {
          bool crossingCorner2 = (searchDir > 0.0)
            ? (prevT < corner2T && stepT >= corner2T)
            : (prevT > corner2T && stepT <= corner2T);
          if (crossingCorner2) {
            crossedCorner2 = true;
            effectiveTargetDist += skipDistGraph;
          }
        }`:"",`

        // Compute offset position at this t
        vec2 stepPos = queryPathPosition(pathId, stepT, source, target);
        vec2 stepNormal = queryPathNormal(pathId, stepT, source, target);
        vec2 offsetPos = stepPos + stepNormal * perpOffset;

        // Distance along offset path
        float segDist = length(offsetPos - prevOffsetPos);

        `).concat(f?`if (accumDist + segDist >= effectiveTargetDist) {
          // Interpolate within segment to find exact t
          float remaining = effectiveTargetDist - accumDist;
          float segT = remaining / max(segDist, 0.0001);
          foundT = mix(prevT, stepT, segT);
          break;
        }`:`if (accumDist + segDist >= targetOffsetDist) {
          // Interpolate within segment to find exact t
          float remaining = targetOffsetDist - accumDist;
          float segT = remaining / max(segDist, 0.0001);
          foundT = mix(prevT, stepT, segT);
          break;
        }`,`

        accumDist += segDist;
        prevOffsetPos = offsetPos;
        prevT = stepT;
        // Update foundT to last valid position in case loop exhausts without finding target
        foundT = stepT;
      }

      charT = foundT;
    }
  }

  // Get position and tangent at final character position
  vec2 pathPos = queryPathPosition(pathId, charT, source, target);
  vec2 tangent = queryPathTangent(pathId, charT, source, target);

  // Compute perpendicular direction (90 degrees from tangent)
  vec2 perpDir = vec2(-tangent.y, tangent.x);

  // Apply perpendicular offset to path position
  vec2 offsetPathPos = pathPos + perpDir * perpOffset;

  // -------------------------------------------------------------------------
  // Step 8: Build character quad
  // -------------------------------------------------------------------------
  // Character size in screen pixels
  vec2 charSizePixels = charSize * fontScale;

  // Character offset from origin to the atlas region's top-left corner.
  // bearingX/bearingY already include the SDF buffer.
  vec2 charOffsetPixels = charOffset * fontScale;

  // The character's local X offset from pathPos (which is at character center)
  float charLocalX = -charAdvance * 0.5 * fontScale;

  // Build quad position:
  // - Start at character origin (charLocalX on X axis, 0 on Y axis = baseline)
  // - Add bearing offset to get to atlas region corner
  // - Add quad corner * size to get vertex position
  vec2 quadPos;
  quadPos.x = charLocalX + charOffsetPixels.x + a_quadCorner.x * charSizePixels.x;
  // charOffset.y = -bearingY (negated), so -charOffsetPixels.y = bearingY * fontScale
  // (distance from baseline to atlas region top, positive = upward)
  // Quad corner (0,0) = bottom-left, (1,1) = top-right
  quadPos.y = -charOffsetPixels.y - charSizePixels.y * (1.0 - a_quadCorner.y);

  // Center vertically on the path by offsetting by half the visual text height
  // VERTICAL_CENTER_RATIO is the distance from baseline to visual center as a ratio of atlas font size
  float verticalCenterOffset = VERTICAL_CENTER_RATIO * ATLAS_FONT_SIZE * fontScale;
  quadPos.y -= verticalCenterOffset;

  // -------------------------------------------------------------------------
  // Step 9: Rotate quad to align with tangent
  // -------------------------------------------------------------------------
  // Rotation matrix from the reading direction
  // readingDir = (cos(angle), sin(angle)), so we can build rotation directly
  vec2 readingDir = tangent * readingSign;
  mat2 rotation = mat2(readingDir.x, readingDir.y, -readingDir.y, readingDir.x);

  // Convert pixel offset to WebGL units for rotation
  `).concat(h?"vec2 quadPosWebGL = quadPos * u_correctionRatio / u_sizeRatio; // Scaled mode":"vec2 quadPosWebGL = quadPos * pixelToGraph; // Fixed mode: use pixelToGraph for zoom-independent size",`

  // Rotate around character center on path
  vec2 rotatedOffset = rotation * quadPosWebGL;

  // Final position in graph space (using offset path position for above/below modes)
  vec2 worldPos = offsetPathPos + rotatedOffset;

  // -------------------------------------------------------------------------
  // Step 10: Transform to clip space
  // -------------------------------------------------------------------------
  vec3 clipPos = u_matrix * vec3(worldPos, 1.0);
  gl_Position = vec4(clipPos.xy, 0.0, 1.0);

  // -------------------------------------------------------------------------
  // Step 11: Texture coordinates
  // -------------------------------------------------------------------------
  // Flip Y for texture coordinates (texture Y goes down, quad Y goes up)
  vec2 texCorner = vec2(a_quadCorner.x, 1.0 - a_quadCorner.y);
  v_texCoord = (a_texCoords.xy + texCorner * a_texCoords.zw) / u_atlasSize;

  // -------------------------------------------------------------------------
  // Step 12: Pass color, border color, and alpha modifier
  // -------------------------------------------------------------------------
  v_color = a_color;
  v_color.a *= bias;
`).concat(e?`  v_borderColor = a_borderColor;
  v_borderColor.a *= bias;
  v_positionMode = positionMode;`:"",`
  v_alphaModifier = alphaModifier;

  // -------------------------------------------------------------------------
  // Step 13: Compute edge fade for soft truncation
  // -------------------------------------------------------------------------
  // Convert fade width from pixels to WebGL units
  `).concat(h?"float fadeWidthWebGL = FADE_WIDTH_PIXELS * u_correctionRatio / u_sizeRatio;":"float fadeWidthWebGL = FADE_WIDTH_PIXELS * pixelToGraph;",`

  // Compute the arc position of THIS VERTEX (not just character center)
  // The quad extends from charCenter - advance/2 to charCenter + advance/2
  // a_quadCorner.x is 0 for left edge, 1 for right edge
  float vertexLocalOffset = readingSign * (a_quadCorner.x - 0.5) * charAdvanceWebGL;
  float vertexArcOffset = charCenterOffset + vertexLocalOffset;

  // Compute distance from body edges (positive = inside body, negative = outside)
  float halfBody = bodyLength * 0.5;
  float distFromStart = vertexArcOffset + halfBody;  // Distance from body start edge
  float distFromEnd = halfBody - vertexArcOffset;    // Distance from body end edge
  float distFromEdge = min(distFromStart, distFromEnd);

  // Compute fade: 0 = fully visible (deep inside body), 1 = fully faded (at body edge)
  // Fade goes from 0 (at 2*fadeWidth inside) to 1 (at body edge)
  // This ensures text is fully transparent before reaching extremities
  v_edgeFade = 1.0 - smoothstep(0.0, fadeWidthWebGL * 2.0, distFromEdge);
}
`);return p}function Bh(){var n=arguments.length>0&&arguments[0]!==void 0?arguments[0]:{},a=n.hasBorder,t=a===void 0?!1:a,e=`#version 300 es
precision highp float;

in vec2 v_texCoord;
in vec4 v_color;
`.concat(t?"in vec4 v_borderColor;":"",`
in float v_edgeFade;  // 0 = fully visible, 1 = fully faded
in float v_alphaModifier;  // 0-1 based on label visibility ratio
in float v_fontScale;  // Ratio of rendered font size to atlas font size
`).concat(t?"in float v_positionMode;  // Position mode (0=over, 1=above, 2=below, 3=auto)":"",`

uniform sampler2D u_atlas;
uniform float u_gamma;
uniform float u_sdfBuffer;
uniform float u_pixelRatio;
`).concat(t?"uniform float u_borderWidth;  // Border width in SDF units (normalized)":"",`

// Fragment output (single target - picking handled via separate pass)
out vec4 fragColor;

void main() {
  #ifdef PICKING_MODE
    // Edge labels are not pickable - discard all fragments in picking mode
    fragColor = vec4(0.0);
    discard;
  #else
  // SDF stores normalized distance: 0.5 = on edge, >0.5 = inside glyph
  float sdfValue = texture(u_atlas, v_texCoord).a;

  // Edge threshold accounting for SDF buffer padding
  float edge = 1.0 - u_sdfBuffer;

  // Scale gamma inversely with font scale so small labels get a wider AA band
  // (smoother) and large labels get a tighter band (sharper).
  float aaWidth = u_gamma / (u_pixelRatio * v_fontScale);

  // Apply edge fade for soft truncation at body boundaries
  // Also apply visibility-based alpha modifier for short edge labels
  float edgeAlpha = (1.0 - v_edgeFade) * v_alphaModifier;

`).concat(t?`  // Fill alpha: fully opaque inside the glyph
  float fillAlpha = smoothstep(edge - aaWidth, edge + aaWidth, sdfValue);

  // Only apply border for "over" position mode (v_positionMode == 0.0)
  // Labels positioned above/below/auto don't overlap the edge line and don't need borders
  if (v_positionMode < 0.5) {
    // Border rendering: compute alpha for both fill and border regions
    // Border extends from (edge - borderWidth) to edge
    float borderEdge = edge - u_borderWidth;

    // Border alpha: opaque in the border region (between borderEdge and edge)
    float borderAlpha = smoothstep(borderEdge - aaWidth, borderEdge + aaWidth, sdfValue);

    // Composite: fill on top of border
    // Border is visible where borderAlpha > 0 but fillAlpha < 1
    vec3 borderColorPremult = v_borderColor.rgb * v_borderColor.a * borderAlpha * edgeAlpha;
    vec3 fillColorPremult = v_color.rgb * v_color.a * fillAlpha * edgeAlpha;

    // Blend fill over border (fill replaces border where fill is opaque)
    float finalBorderAlpha = borderAlpha * (1.0 - fillAlpha);
    vec3 finalColor = fillColorPremult + v_borderColor.rgb * v_borderColor.a * finalBorderAlpha * edgeAlpha;
    float finalAlpha = (v_color.a * fillAlpha + v_borderColor.a * finalBorderAlpha) * edgeAlpha;

    fragColor = vec4(finalColor, finalAlpha);
  } else {
    // No border for above/below/auto positions - simple text rendering
    float finalAlpha = v_color.a * fillAlpha * edgeAlpha;
    fragColor = vec4(v_color.rgb * finalAlpha, finalAlpha);
  }`:`  // Smooth transition from transparent to opaque at glyph edge
  float alpha = smoothstep(edge - aaWidth, edge + aaWidth, sdfValue);

  // Premultiplied alpha output
  float finalAlpha = v_color.a * alpha * edgeAlpha;
  fragColor = vec4(v_color.rgb * finalAlpha, finalAlpha);`,`
  #endif
}
`);return e}function Uh(n){var a=arguments.length>1&&arguments[1]!==void 0?arguments[1]:!1,t=arguments.length>2&&arguments[2]!==void 0?arguments[2]:"fixed",e=["u_matrix","u_sizeRatio","u_correctionRatio","u_pixelRatio","u_cameraAngle","u_sdfBufferPixels","u_resolution","u_atlasSize","u_atlas","u_gamma","u_sdfBuffer","u_nodeDataTexture","u_nodeDataTextureWidth","u_edgeDataTexture","u_edgeDataTextureWidth","u_edgeFrameTexture","u_edgeFrameTextureWidth","u_edgeAttributeTexture","u_edgeAttributeTextureWidth","u_edgeAttributeTexelsPerEdge"];t==="scaled"&&e.push("u_zoomSizeRatio"),a&&e.push("u_borderWidth");var r=z(n),i;try{for(r.s();!(i=r.n()).done;){var o=i.value,s=z(o.uniforms),l;try{for(s.s();!(l=s.n()).done;){var u=l.value;e.includes(u.name)||e.push(u.name)}}catch(d){s.e(d)}finally{s.f()}}}catch(d){r.e(d)}finally{r.f()}return e}function Oh(n){var a=n.hasBorder,t=a===void 0?!1:a,e=n.fontSizeMode,r=e===void 0?"fixed":e;return{vertexShader:zh(n),fragmentShader:Bh({hasBorder:t}),uniforms:Uh(n.paths,t,r)}}var Wh=new Map;function Hh(n){switch(n){case"over":return 0;case"above":return 1;case"below":return 2;case"auto":return 3;default:return 0}}function $h(n,a,t,e){var r=e.color,i=e.margin,o=e.textBorder,s=Xo(e),l=s.paths,u=s.fontSizeMode,d=s.minVisibilityThreshold,c=s.fullVisibilityThreshold,h=s.keepUpright,f=!!o,g=Oh({paths:l,hasBorder:f,fontSizeMode:u,minVisibilityThreshold:d,fullVisibilityThreshold:c,keepUpright:h}),m=(function(v){function p(b,y,_){var x;J(this,p),x=le(this,p,[b,y,_]),A(x,"atlasTexture",null),A(x,"atlasNeedsUpdate",!1),A(x,"refreshTimeout",null),A(x,"labelGlyphCache",new Map),A(x,"edgeAttributeTexture",null);var T=st();if(x.attributeLayout=ke([].concat(q(l),[T])),x.attrDescriptors=da([].concat(q(l),[T]),x.attributeLayout),x.edgeAttributeTexture=new ua(b,x.attributeLayout),x.packedAttributeData=new Float32Array(x.attributeLayout.floatsPerItem),x.atlasManager=new ut,x.gamma=.025,x.sdfBuffer=Me.cutoff,x.atlasTexture=b.createTexture(),!x.atlasTexture)throw new Error("EdgeLabelProgram: failed to create atlas texture");b.bindTexture(b.TEXTURE_2D,x.atlasTexture),b.texParameteri(b.TEXTURE_2D,b.TEXTURE_WRAP_S,b.CLAMP_TO_EDGE),b.texParameteri(b.TEXTURE_2D,b.TEXTURE_WRAP_T,b.CLAMP_TO_EDGE),b.texParameteri(b.TEXTURE_2D,b.TEXTURE_MIN_FILTER,b.LINEAR),b.texParameteri(b.TEXTURE_2D,b.TEXTURE_MAG_FILTER,b.LINEAR),b.bindTexture(b.TEXTURE_2D,null),x.atlasManager.on(ut.ATLAS_UPDATED_EVENT,function(){x.atlasNeedsUpdate=!0,x.refreshTimeout!==null&&clearTimeout(x.refreshTimeout),x.refreshTimeout=setTimeout(function(){x.refreshTimeout=null,x.renderer.refresh()},0)});var w={family:"sans-serif",weight:"normal",style:"normal"};return x.defaultFontKey=x.atlasManager.registerFont(w),x}return ue(p,v),ee(p,[{key:"getDefinition",value:function(){var y=WebGL2RenderingContext,_=y.FLOAT,x=y.UNSIGNED_BYTE,T=y.TRIANGLE_STRIP,w=new Set,S=[],D=z(l),k;try{for(D.s();!(k=D.n()).done;){var R=k.value,E=z(R.attributes),C;try{for(E.s();!(C=E.n()).done;){var L=C.value,I=L.name.startsWith("a_")?L.name:"a_".concat(L.name);w.has(I)||(w.add(I),S.push({name:I,size:L.size,type:L.type}))}}catch(M){E.e(M)}finally{E.f()}}}catch(M){D.e(M)}finally{D.f()}return{VERTICES:4,VERTEX_SHADER_SOURCE:g.vertexShader,FRAGMENT_SHADER_SOURCE:g.fragmentShader,METHOD:T,UNIFORMS:g.uniforms,ATTRIBUTES:[{name:"a_edgeIndex",size:1,type:_},{name:"a_edgeAttrIndex",size:1,type:_},{name:"a_baseFontSize",size:1,type:_},{name:"a_charMetrics",size:4,type:_},{name:"a_charDims",size:4,type:_},{name:"a_texCoords",size:4,type:_},{name:"a_labelParams",size:2,type:_},{name:"a_color",size:4,type:x,normalized:!0}].concat(q(f?[{name:"a_borderColor",size:4,type:x,normalized:!0}]:[]),q(S.filter(function(M){return!["a_curvature","curvature"].includes(M.name)}))),CONSTANT_ATTRIBUTES:[{name:"a_quadCorner",size:2,type:_}],CONSTANT_DATA:[[0,0],[1,0],[0,1],[1,1]]}}},{key:"prepareLabelGlyphs",value:function(y,_){if(_.hidden||!_.text){this.labelGlyphCache.delete(y);return}var x=_.text,T=_.fontKey||this.defaultFontKey;this.atlasManager.ensureGlyphs(x,T);var w=[],S=[],D=0,k=z(x),R;try{for(k.s();!(R=k.n()).done;){var E=R.value,C=E.codePointAt(0);if(C===void 0){w.push(void 0),S.push(D);continue}var L=this.atlasManager.getGlyph(C,T);w.push(L),S.push(D),L&&(D+=L.advance)}}catch(I){k.e(I)}finally{k.f()}this.labelGlyphCache.set(y,{glyphs:w,xOffsets:S,totalWidth:D})}},{key:"processCharacter",value:function(y,_,x,T){var w,S,D,k=this.floats,R=this.STRIDE,E=y*R,C=this.labelGlyphCache.get(_.parentKey);if(!C||!C.glyphs[T]){for(var L=0;L<R;L++)k[E+L]=0;return}var I=C.glyphs[T],M=C.xOffsets[T],N=p.labelColor,F=N&&ne(N)==="object"&&"color"in N&&N.color?N.color:_.color,P=De(F),G=E;k[G++]=_.edgeIndex,k[G++]=(w=(S=this.edgeAttributeTexture)===null||S===void 0?void 0:S.getIndex(_.parentKey))!==null&&w!==void 0?w:0,k[G++]=_.size,k[G++]=M,k[G++]=I.advance,k[G++]=C.totalWidth,k[G++]=Hh(_.position),k[G++]=I.atlasWidth,k[G++]=I.atlasHeight,k[G++]=I.bearingX,k[G++]=-I.bearingY,k[G++]=I.atlasX,k[G++]=I.atlasY,k[G++]=I.atlasWidth,k[G++]=I.atlasHeight;var V=(D=p.labelMargin)!==null&&D!==void 0?D:_.margin;if(k[G++]=V,k[G++]=0,k[G++]=P,f&&o){var W;typeof o.color=="string"?W=o.color:W=o.color.color||"#ffffff",k[G++]=De(W)}var Z=new Set,j=z(l),K;try{for(j.s();!(K=j.n()).done;){var me=K.value,fe=z(me.attributes),Se;try{for(fe.s();!(Se=fe.n()).done;){var ze=Se.value,je=ze.name.startsWith("a_")?ze.name.slice(2):ze.name;if(je!=="curvature"&&!Z.has(je)){Z.add(je);for(var Fe=0;Fe<ze.size;Fe++)k[G++]=0}}}catch(qe){fe.e(qe)}finally{fe.f()}}}catch(qe){j.e(qe)}finally{j.f()}}},{key:"processEdgeLabel",value:function(y,_,x){if(this.prepareLabelGlyphs(y,x),this.edgeAttributeTexture&&!x.hidden&&x.text){this.edgeAttributeTexture.allocate(y);var T=this.packedAttributeData;ca(this.attrDescriptors,x.edgeAttributes,T,"",Wh,0),this.edgeAttributeTexture.updateAllAttributes(y,T)}return pe(p,"processLabel",this,3)([y,_,x])}},{key:"updateAtlasTexture",value:function(){if(this.atlasNeedsUpdate){var y=this.normalProgram.gl,_=this.atlasManager.getTextures();if(_.length!==0){var x=_[0];y.bindTexture(y.TEXTURE_2D,this.atlasTexture),y.texImage2D(y.TEXTURE_2D,0,y.RGBA,x.width,x.height,0,y.RGBA,y.UNSIGNED_BYTE,x.data),y.bindTexture(y.TEXTURE_2D,null),this.atlasNeedsUpdate=!1}}}},{key:"setUniforms",value:function(y,_){var x=_.gl,T=_.uniformLocations,w=this.atlasManager.getTextures(),S=w.length>0?[w[0].width,w[0].height]:[1,1];if(x.uniformMatrix3fv(T.u_matrix,!1,y.matrix),x.uniform1f(T.u_sizeRatio,y.sizeRatio),x.uniform1f(T.u_correctionRatio,y.correctionRatio),x.uniform1f(T.u_pixelRatio,y.pixelRatio),x.uniform1f(T.u_cameraAngle,y.cameraAngle),x.uniform1f(T.u_sdfBufferPixels,Me.buffer),x.uniform2f(T.u_resolution,y.width,y.height),x.uniform2f(T.u_atlasSize,S[0],S[1]),x.uniform1f(T.u_gamma,this.gamma),x.uniform1f(T.u_sdfBuffer,this.sdfBuffer),x.activeTexture(x.TEXTURE0),x.bindTexture(x.TEXTURE_2D,this.atlasTexture),x.uniform1i(T.u_atlas,0),T.u_nodeDataTexture!==void 0&&x.uniform1i(T.u_nodeDataTexture,y.nodeDataTextureUnit),T.u_nodeDataTextureWidth!==void 0&&x.uniform1i(T.u_nodeDataTextureWidth,y.nodeDataTextureWidth),T.u_edgeDataTexture!==void 0&&x.uniform1i(T.u_edgeDataTexture,y.edgeDataTextureUnit),T.u_edgeDataTextureWidth!==void 0&&x.uniform1i(T.u_edgeDataTextureWidth,y.edgeDataTextureWidth),T.u_edgeFrameTexture!==void 0&&x.uniform1i(T.u_edgeFrameTexture,y.edgeFrameTextureUnit),T.u_edgeFrameTextureWidth!==void 0&&x.uniform1i(T.u_edgeFrameTextureWidth,y.edgeFrameTextureWidth),f&&o&&T.u_borderWidth!==void 0){var D=o.width/Me.buffer*this.sdfBuffer;x.uniform1f(T.u_borderWidth,D)}if(this.edgeAttributeTexture&&T.u_edgeAttributeTexture!==void 0&&(this.edgeAttributeTexture.bind(nt),x.uniform1i(T.u_edgeAttributeTexture,nt),x.uniform1i(T.u_edgeAttributeTextureWidth,this.edgeAttributeTexture.getTextureWidth()),x.uniform1i(T.u_edgeAttributeTexelsPerEdge,this.edgeAttributeTexture.getTexelsPerItem())),u==="scaled"&&T.u_zoomSizeRatio!==void 0){var k=this.renderer.getSetting("zoomToSizeRatioFunction"),R=1/k(y.zoomRatio);x.uniform1f(T.u_zoomSizeRatio,R)}}},{key:"renderProgram",value:function(y,_){this.updateAtlasTexture(),this.atlasManager.hasPendingGlyphs()&&(this.atlasManager.flush(),this.updateAtlasTexture()),this.edgeAttributeTexture&&this.edgeAttributeTexture.upload(),pe(p,"renderProgram",this,3)([y,_])}},{key:"registerFont",value:function(y){var _=arguments.length>1&&arguments[1]!==void 0?arguments[1]:"normal",x=arguments.length>2&&arguments[2]!==void 0?arguments[2]:"normal";return this.atlasManager.registerFont({family:y,weight:_,style:x})}},{key:"getAtlasManager",value:function(){return this.atlasManager}},{key:"ensureGlyphsReady",value:function(y,_){var x=_||this.defaultFontKey,T=z(y),w;try{for(T.s();!(w=T.n()).done;){var S=w.value;this.atlasManager.ensureGlyphs(S,x)}}catch(D){T.e(D)}finally{T.f()}this.atlasManager.flush()}},{key:"measureLabelAtlasWidth",value:function(y,_){var x=_||this.defaultFontKey;this.atlasManager.ensureGlyphs(y,x),this.atlasManager.hasPendingGlyphs()&&this.atlasManager.flush();var T=0,w=z(y),S;try{for(w.s();!(S=w.n()).done;){var D=S.value,k=D.codePointAt(0);if(k!==void 0){var R=this.atlasManager.getGlyph(k,x);R&&(T+=R.advance)}}}catch(E){w.e(E)}finally{w.f()}return T}},{key:"measureLabel",value:function(y,_,x){var T=this.measureLabelAtlasWidth(y,x),w=_/Me.fontSize;return{width:T*w,height:_,textHeight:_}}},{key:"kill",value:function(){var y=this.normalProgram.gl;this.refreshTimeout!==null&&(clearTimeout(this.refreshTimeout),this.refreshTimeout=null),this.atlasTexture&&(y.deleteTexture(this.atlasTexture),this.atlasTexture=null),this.edgeAttributeTexture&&(this.edgeAttributeTexture.kill(),this.edgeAttributeTexture=null),this.atlasManager.destroy(),this.labelGlyphCache.clear(),pe(p,"kill",this,3)([])}}])})(Bo);return A(m,"labelColor",r),A(m,"labelMargin",i),new m(n,a,t)}function Vh(){var n=`
// No extremity - always returns positive (outside)
float extremity_none(vec2 uv, float lengthRatio, float widthRatio) {
  return 1.0;
}
`;return{name:"none",glsl:n,length:0,widthFactor:1,margin:0,uniforms:[],attributes:[]}}function Ko(n,a,t,e,r,i,o){var s,l,u=$o(e),d=u.paths,c=u.layers,h=u.defaultHead,f=u.defaultTail,g=[Vh()].concat(q(u.extremities)),m={},v={};d.forEach(function(E,C){return m[E.name]=C}),g.forEach(function(E,C){return v[E.name]=C});var p=(s=v[h])!==null&&s!==void 0?s:0,b=(l=v[f])!==null&&l!==void 0?l:0,y=null,_=ke([].concat(q(d),q(c))),x=(function(E){function C(L,I,M){var N;J(this,C),y||(y=wo({paths:d,extremities:g,layers:c,antialias:r})),N=le(this,C,[L,I,M]),A(N,"layerLifecycles",new Map),A(N,"needsShaderRegeneration",!1),A(N,"edgeAttributeTexture",null),A(N,"layout",_),A(N,"attrDescriptors",[]),A(N,"lifecycleIndexOffset",d.length),N._pickingBuffer=I,N.edgeAttributeTexture=new ua(L,N.layout),N.packedAttributeData=new Float32Array(N.layout.floatsPerItem),c.forEach(function(P,G){if(P.lifecycle){var V={gl:L,renderer:{refresh:function(){return M.refresh()}},getUniformLocation:function(Z){return L.getUniformLocation(N.normalProgram.program,Z)},requestShaderRegeneration:function(){N.needsShaderRegeneration=!0},requestRefresh:function(){M.refresh()}};N.layerLifecycles.set(G,P.lifecycle(V))}}),N.layerLifecycles.forEach(function(P){var G;return(G=P.init)===null||G===void 0?void 0:G.call(P)});var F=new Map;return N.layerLifecycles.forEach(function(P,G){P.getAttributeData&&F.set(d.length+G,P)}),N.attrDescriptors=da([].concat(q(d),q(c)),N.layout,F),N}return ue(C,E),ee(C,[{key:"getAttributeTexture",value:function(){return this.edgeAttributeTexture}},{key:"resolveEdgeIds",value:function(I,M,N){var F=I,P=0,G=p,V=b,W=M?F.selfLoopPath:N&&F.parallelPath?F.parallelPath:F.path;W&&m[W]!==void 0&&(P=m[W]),F.head&&F.head!=="none"&&v[F.head]!==void 0&&(G=v[F.head]),F.tail&&F.tail!=="none"&&v[F.tail]!==void 0&&(V=v[F.tail]);var Z=g[G],j=g[V];return{pathId:P,headId:G,tailId:V,headLengthRatio:Oe(Z.length)?0:Z.length,tailLengthRatio:Oe(j.length)?0:j.length}}},{key:"getDefinition",value:function(){var I=WebGL2RenderingContext,M=I.TRIANGLE_STRIP,N=M,F=y;return{VERTICES:F.verticesPerEdge,VERTEX_SHADER_SOURCE:F.vertexShader,FRAGMENT_SHADER_SOURCE:F.fragmentShader,METHOD:N,UNIFORMS:F.uniforms,ATTRIBUTES:F.attributes,CONSTANT_ATTRIBUTES:F.constantAttributes,CONSTANT_DATA:F.constantData}}},{key:"maybeRegenerateShaders",value:function(){var I=this;if(this.needsShaderRegeneration){this.needsShaderRegeneration=!1;var M=c.map(function(Z,j){var K=I.layerLifecycles.get(j);return K!=null&&K.regenerate?K.regenerate():Z});y=wo({paths:d,extremities:g,layers:M,antialias:this.renderer.getSetting("antialiasEdges")});var N=this.normalProgram.gl,F=this.normalProgram,P=F.program,G=F.buffer,V=F.vertexShader,W=F.fragmentShader;N.deleteProgram(P),N.deleteBuffer(G),N.deleteShader(V),N.deleteShader(W),this.normalProgram=this.getProgramInfo("normal",N,y.vertexShader,y.fragmentShader,this._pickingBuffer)}}},{key:"process",value:function(I,M,N,F,P,G){var V=M*this.STRIDE;if(P.visibility==="hidden"||N.visibility==="hidden"||F.visibility==="hidden"){for(var W=V+this.STRIDE;V<W;V++)this.floats[V]=0;this.floats[M*this.STRIDE]=Mo;return}this.processVisibleItem(Dt(I),V,N,F,P,G)}},{key:"processVisibleItem",value:function(I,M,N,F,P,G){var V,W=this.floats,Z=this.ints;W[M++]=G,W[M++]=De(P.color),Z[M++]=I,W[M++]=(V=P.opacity)!==null&&V!==void 0?V:1;var j=this.packedAttributeData;ca(this.attrDescriptors,P,j,P.color,this.layerLifecycles,this.lifecycleIndexOffset),this.edgeAttributeTexture.updateAllAttributesAtRow(G,j)}},{key:"setUniforms",value:function(I,M){var N=this,F=M.gl,P=M.uniformLocations;P.u_matrix&&F.uniformMatrix3fv(P.u_matrix,!1,I.matrix),P.u_sizeRatio&&F.uniform1f(P.u_sizeRatio,I.sizeRatio),P.u_correctionRatio&&F.uniform1f(P.u_correctionRatio,I.correctionRatio),P.u_zoomRatio&&F.uniform1f(P.u_zoomRatio,I.zoomRatio),P.u_pixelRatio&&F.uniform1f(P.u_pixelRatio,I.pixelRatio),P.u_cameraAngle&&F.uniform1f(P.u_cameraAngle,I.cameraAngle),P.u_feather&&F.uniform1f(P.u_feather,I.antiAliasingFeather),P.u_minEdgeThickness&&F.uniform1f(P.u_minEdgeThickness,I.minEdgeThickness),P.u_pickingPadding&&F.uniform1f(P.u_pickingPadding,I.edgePickingPadding),P.u_nodeDataTexture&&F.uniform1i(P.u_nodeDataTexture,I.nodeDataTextureUnit),P.u_nodeDataTextureWidth&&F.uniform1i(P.u_nodeDataTextureWidth,I.nodeDataTextureWidth),P.u_edgeDataTexture&&F.uniform1i(P.u_edgeDataTexture,I.edgeDataTextureUnit),P.u_edgeDataTextureWidth&&F.uniform1i(P.u_edgeDataTextureWidth,I.edgeDataTextureWidth),P.u_edgeFrameTexture&&F.uniform1i(P.u_edgeFrameTexture,I.edgeFrameTextureUnit),P.u_edgeFrameTextureWidth&&F.uniform1i(P.u_edgeFrameTextureWidth,I.edgeFrameTextureWidth),this.edgeAttributeTexture&&this.layout.floatsPerItem>0&&(this.edgeAttributeTexture.bind(nt),P.u_edgeAttributeTexture&&F.uniform1i(P.u_edgeAttributeTexture,nt),P.u_edgeAttributeTextureWidth&&F.uniform1i(P.u_edgeAttributeTextureWidth,this.edgeAttributeTexture.getTextureWidth()),P.u_edgeAttributeTexelsPerEdge&&F.uniform1i(P.u_edgeAttributeTexelsPerEdge,this.edgeAttributeTexture.getTexelsPerItem()));var G=new Set;d.forEach(function(V){V.uniforms.forEach(function(W){G.has(W.name)||(G.add(W.name),N.setTypedUniform(W,M))})}),g.forEach(function(V){V.uniforms.forEach(function(W){G.has(W.name)||(G.add(W.name),N.setTypedUniform(W,M))})}),c.forEach(function(V){V.uniforms.forEach(function(W){G.has(W.name)||(G.add(W.name),N.setTypedUniform(W,M))})})}},{key:"render",value:function(I,M,N){this.maybeRegenerateShaders(),pe(C,"render",this,3)([I,M,N])}},{key:"renderProgram",value:function(I,M){this.layerLifecycles.forEach(function(N){var F;return(F=N.beforeRender)===null||F===void 0?void 0:F.call(N)}),pe(C,"renderProgram",this,3)([I,M])}},{key:"uploadAttributeTexture",value:function(){this.edgeAttributeTexture&&this.layout.floatsPerItem>0&&this.edgeAttributeTexture.upload()}},{key:"kill",value:function(){this.layerLifecycles.forEach(function(I){var M;return(M=I.kill)===null||M===void 0?void 0:M.call(I)}),this.edgeAttributeTexture&&(this.edgeAttributeTexture.kill(),this.edgeAttributeTexture=null),pe(C,"kill",this,3)([])}}])})(ct),T=g[p],w=g[b],S=U({paths:d,headLengthRatio:Oe(T.length)?0:T.length,tailLengthRatio:Oe(w.length)?0:w.length},e.label),D=Xo(S),k=function(){return{labelProgram:$h(n,null,t,S),labelBackgroundProgram:Nh(n,a,t,{shaderConfig:D})}},R=new wh(n,{paths:d,extremities:g,layers:c,nodeShapes:i,nodeLayers:o});return{edgeProgram:new x(n,null,t),createLabelPrograms:k,framePass:R}}function jh(n){return ne(n)==="object"&&"uniforms"in n&&Array.isArray(n.uniforms)}function qh(n){return ne(n)==="object"&&"uniforms"in n&&"attributes"in n&&"glsl"in n}function Xh(n){return ne(n)==="object"&&"uniforms"in n&&"attributes"in n&&"segments"in n}function Kh(n){return ne(n)==="object"&&"uniforms"in n&&"attributes"in n&&"length"in n}function Yh(n){return ne(n)==="object"&&"uniforms"in n&&"attributes"in n&&"glsl"in n}function Zh(n){return ne(n)==="object"&&"glsl"in n&&"name"in n&&!("uniforms"in n)}function Qh(n){return ne(n)==="object"&&"glsl"in n&&"name"in n&&!("uniforms"in n)}function Jh(n){return ne(n)==="object"&&"glsl"in n&&"name"in n&&!("uniforms"in n)}function ef(n){if(jh(n))return n;if(Zh(n))return{name:n.name,glsl:n.glsl,inradiusFactor:n.inradiusFactor,uniforms:[]};throw new Error("Invalid node shape specification: ".concat(JSON.stringify(n)))}function tf(n){if(qh(n))return n;if($i(n))return{name:n.name,glsl:n.glsl,uniforms:[],attributes:[]};throw new Error("Invalid node layer specification: ".concat(JSON.stringify(n)))}function nf(n){if(Xh(n))return n;if(Qh(n))return{name:n.name,glsl:n.glsl,segments:n.segments,uniforms:[],attributes:[]};throw new Error("Invalid edge path specification: ".concat(JSON.stringify(n)))}function af(n){if(Yh(n))return n;if(Vi(n))return{name:n.name,glsl:n.glsl,uniforms:[],attributes:[]};throw new Error("Invalid edge layer specification: ".concat(JSON.stringify(n)))}function rf(n){if(Kh(n))return n;if(Jh(n))return{name:n.name,glsl:n.glsl,length:n.length,widthFactor:n.widthFactor,margin:0,uniforms:[],attributes:[]};throw new Error("Invalid edge extremity specification: ".concat(JSON.stringify(n)))}function Yo(n){var a,t,e=(a=n?.shapes)!==null&&a!==void 0?a:Lt.shapes,r=(t=n?.layers)!==null&&t!==void 0?t:Lt.layers,i=e.map(ef),o=r.map(tf);if(i.length===0)throw new Error("At least one node shape must be specified.");if(o.length===0)throw new Error("At least one node layer must be specified.");return{shapes:i,layers:o}}function of(n){var a,t,e,r=(a=n?.paths)!==null&&a!==void 0?a:kt.paths,i=(t=n?.extremities)!==null&&t!==void 0?t:kt.extremities,o=(e=n?.layers)!==null&&e!==void 0?e:kt.layers,s=r.map(nf),l=i.map(rf).filter(function(d){return d!==null}),u=o.map(af);if(s.length===0)throw new Error("At least one edge path must be specified.");if(u.length===0)throw new Error("At least one edge layer must be specified.");return{paths:s,extremities:l,layers:u}}function Zo(n,a){var t={},e=z(n),r;try{for(e.s();!(r=e.n()).done;){var i=r.value;i.variables&&Object.assign(t,i.variables)}}catch(o){e.e(o)}finally{e.f()}return Object.assign(t,a||{}),t}function Qo(n,a,t,e,r){var i=Yo(e),o=i.shapes,s=i.layers,l=Zo(o,e?.variables),u=Oo(n,a,t,{shapes:o,layers:s,label:e?.label,backdrop:e?.backdrop,labelAttachments:e?.labelAttachments},r);return U(U({},u),{},{variables:l})}function Jo(n,a,t,e,r,i){var o=of(e),s=o.paths,l=o.extremities,u=o.layers,d=Yo(i),c=d.shapes,h=d.layers,f=Zo(s,e?.variables),g=Ko(n,a,t,{paths:s,extremities:l,layers:u,defaultHead:e?.defaultHead,defaultTail:e?.defaultTail,label:e?.label},r,c,h);return U(U({},g),{},{variables:f,paths:s})}var sf=2;function es(n,a,t){var e=arguments.length>3&&arguments[3]!==void 0?arguments[3]:sf,r=a.canvas,i=r.width,o=r.height,s=t.x,l=t.y,u=t.rowHeight,d=t.maxRowWidth,c={},h=[],f=z(n),g;try{for(f.s();!(g=f.n()).done;){var m=g.value,v=m.width+e,p=m.height+e;if(v>i||p>o||s+v>i&&l+u+p>o){h.push(m);continue}s+v>i&&(d=Math.max(d,s),s=0,l+=u,u=p),m.draw(a,s,l),c[m.key]={x:s,y:l,width:m.width,height:m.height},s+=v,u=Math.max(u,p)}}catch(b){f.e(b)}finally{f.f()}return d=Math.max(d,s),{atlas:c,cursor:{x:s,y:l,rowHeight:u,maxRowWidth:d},remaining:h}}function xe(n,a,t,e){var r=Object.defineProperty;try{r({},"",{})}catch{r=0}xe=function(i,o,s,l){function u(d,c){xe(i,d,function(h){return this._invoke(d,c,h)})}o?r?r(i,o,{value:s,enumerable:!l,configurable:!l,writable:!l}):i[o]=s:(u("next",0),u("throw",1),u("return",2))},xe(n,a,t,e)}function _e(){var n,a,t=typeof Symbol=="function"?Symbol:{},e=t.iterator||"@@iterator",r=t.toStringTag||"@@toStringTag";function i(f,g,m,v){var p=g&&g.prototype instanceof s?g:s,b=Object.create(p.prototype);return xe(b,"_invoke",(function(y,_,x){var T,w,S,D=0,k=x||[],R=!1,E={p:0,n:0,v:n,a:C,f:C.bind(n,4),d:function(L,I){return T=L,w=0,S=n,E.n=I,o}};function C(L,I){for(w=L,S=I,a=0;!R&&D&&!M&&a<k.length;a++){var M,N=k[a],F=E.p,P=N[2];L>3?(M=P===I)&&(S=N[(w=N[4])?5:(w=3,3)],N[4]=N[5]=n):N[0]<=F&&((M=L<2&&F<N[1])?(w=0,E.v=I,E.n=N[1]):F<P&&(M=L<3||N[0]>I||I>P)&&(N[4]=L,N[5]=I,E.n=P,w=0))}if(M||L>1)return o;throw R=!0,I}return function(L,I,M){if(D>1)throw TypeError("Generator is already running");for(R&&I===1&&C(I,M),w=I,S=M;(a=w<2?n:S)||!R;){T||(w?w<3?(w>1&&(E.n=-1),C(w,S)):E.n=S:E.v=S);try{if(D=2,T){if(w||(L="next"),a=T[L]){if(!(a=a.call(T,S)))throw TypeError("iterator result is not an object");if(!a.done)return a;S=a.value,w<2&&(w=0)}else w===1&&(a=T.return)&&a.call(T),w<2&&(S=TypeError("The iterator does not provide a '"+L+"' method"),w=1);T=n}else if((a=(R=E.n<0)?S:y.call(_,E))!==o)break}catch(N){T=n,w=1,S=N}finally{D=1}}return{value:a,done:R}}})(f,m,v),!0),b}var o={};function s(){}function l(){}function u(){}a=Object.getPrototypeOf;var d=[][e]?a(a([][e]())):(xe(a={},e,function(){return this}),a),c=u.prototype=s.prototype=Object.create(d);function h(f){return Object.setPrototypeOf?Object.setPrototypeOf(f,u):(f.__proto__=u,xe(f,r,"GeneratorFunction")),f.prototype=Object.create(c),f}return l.prototype=u,xe(c,"constructor",u),xe(u,"constructor",l),l.displayName="GeneratorFunction",xe(u,r,"GeneratorFunction"),xe(c),xe(c,r,"Generator"),xe(c,e,function(){return this}),xe(c,"toString",function(){return"[object Generator]"}),(_e=function(){return{w:i,m:h}})()}function ts(n,a,t,e,r,i,o){try{var s=n[i](o),l=s.value}catch(u){return void t(u)}s.done?a(l):Promise.resolve(l).then(e,r)}function Wt(n){return function(){var a=this,t=arguments;return new Promise(function(e,r){var i=n.apply(a,t);function o(l){ts(i,e,r,o,s,"next",l)}function s(l){ts(i,e,r,o,s,"throw",l)}o(void 0)})}}var fa=new Map,ns=!1;function lf(n){return new Promise(function(a,t){var e=new FileReader;e.onload=function(){return a(e.result)},e.onerror=t,e.readAsDataURL(n)})}function uf(n){if(!fa.has(n)){var a=fetch(n).then(function(t){return t.blob()}).then(lf).catch(function(){return fa.delete(n),null});fa.set(n,a)}return fa.get(n)}function df(n){return Er.apply(this,arguments)}function Er(){return Er=Wt(_e().m(function n(a){var t,e,r;return _e().w(function(i){for(;;)switch(i.n){case 0:return t=document.createElement("div"),t.innerHTML=a,e=Array.from(t.querySelectorAll("img[src]")),r=e.filter(function(o){return!o.getAttribute("src").startsWith("data:")}),i.n=1,Promise.all(r.map((function(){var o=Wt(_e().m(function s(l){var u;return _e().w(function(d){for(;;)switch(d.n){case 0:return d.n=1,uf(l.getAttribute("src"));case 1:u=d.v,u&&l.setAttribute("src",u);case 2:return d.a(2)}},s)}));return function(s){return o.apply(this,arguments)}})()));case 1:return i.a(2,t.innerHTML)}},n)})),Er.apply(this,arguments)}function as(n){return Ar.apply(this,arguments)}function Ar(){return Ar=Wt(_e().m(function n(a){var t,e,r,i,o,s,l,u,d,c,h,f,g,m=arguments;return _e().w(function(v){for(;;)switch(v.n){case 0:if(t=m.length>1&&m[1]!==void 0?m[1]:1,e=a instanceof SVGElement?new XMLSerializer().serializeToString(a):a,r=new DOMParser,i=r.parseFromString(e,"image/svg+xml"),o=i.querySelector("svg"),o){v.n=1;break}return v.a(2,null);case 1:if(s=parseFloat(o.getAttribute("width")||""),l=parseFloat(o.getAttribute("height")||""),(!(s>0)||!(l>0))&&(u=o.getAttribute("viewBox"),u&&(d=u.trim().split(/[\s,]+/),s=parseFloat(d[2]),l=parseFloat(d[3]))),!(!(s>0)||!(l>0))){v.n=2;break}return console.warn("Sigma: SVG label attachment has no parseable dimensions \u2014 skipped."),v.a(2,null);case 2:return c=Math.ceil(s*t),h=Math.ceil(l*t),f=new Blob([e],{type:"image/svg+xml"}),g=URL.createObjectURL(f),v.a(2,new Promise(function(p){var b=new Image;b.onload=function(){var y=document.createElement("canvas");y.width=c,y.height=h,y.getContext("2d").drawImage(b,0,0,c,h),URL.revokeObjectURL(g);try{y.getContext("2d").getImageData(0,0,1,1)}catch(_){if(_ instanceof DOMException&&_.name==="SecurityError"){ns||(ns=!0,console.warn('Sigma: A label attachment was skipped because the rendered canvas is tainted. SVG with <foreignObject> (used by the "html" attachment type) is blocked in Chromium and Safari. Use type: "canvas" with Canvas 2D rendering instead.')),p(null);return}throw _}p(y)},b.onerror=function(){URL.revokeObjectURL(g),p(null)},b.src=g}))}},n)})),Ar.apply(this,arguments)}function cf(n,a){var t=document.createElement("div");t.style.cssText="position:fixed;left:-99999px;top:0;visibility:hidden;width:max-content;height:max-content",t.innerHTML=(a?"<style>".concat(a,"</style>"):"")+n,document.body.appendChild(t);var e=t.getBoundingClientRect(),r=e.width,i=e.height;return document.body.removeChild(t),{width:Math.ceil(r),height:Math.ceil(i)}}function hf(n,a,t,e){return wr.apply(this,arguments)}function wr(){return wr=Wt(_e().m(function n(a,t,e,r){var i,o,s,l,u,d,c,h,f=arguments;return _e().w(function(g){for(;;)switch(g.n){case 0:return i=f.length>4&&f[4]!==void 0?f[4]:1,o=a instanceof HTMLElement?a.outerHTML:a,g.n=1,df(o);case 1:return s=g.v,(e==null||r==null)&&(l=cf(s,t),e=e??l.width,r=r??l.height),u=Math.ceil(e*i),d=Math.ceil(r*i),c=t?"<style>".concat(t,"</style>"):"",h='<svg xmlns="http://www.w3.org/2000/svg" '+'width="'.concat(u,'" height="').concat(d,'" viewBox="0 0 ').concat(e," ").concat(r,'">')+'<foreignObject width="'.concat(e,'" height="').concat(r,'">')+'<body xmlns="http://www.w3.org/1999/xhtml" style="margin:0;padding:0">'.concat(c).concat(s,"</body>")+"</foreignObject></svg>",g.a(2,as(h,1))}},n)})),wr.apply(this,arguments)}function ff(n){return Rr.apply(this,arguments)}function Rr(){return Rr=Wt(_e().m(function n(a){var t,e=arguments,r;return _e().w(function(i){for(;;)switch(i.n){case 0:t=e.length>1&&e[1]!==void 0?e[1]:1,r=a.type,i.n=r==="canvas"?1:r==="svg"?2:r==="html"?3:4;break;case 1:return i.a(2,a.canvas);case 2:return i.a(2,as(a.svg,t));case 3:return i.a(2,hf(a.html,a.css,a.width,a.height,t));case 4:return i.a(2)}},n)})),Rr.apply(this,arguments)}var Ot=2048,rs=(function(){function n(a,t,e){J(this,n),A(this,"cache",new Map),A(this,"pending",new Set),A(this,"atlas",{}),A(this,"glTexture",null),A(this,"dirty",!0),this.gl=a,this.renderers=t,this.scheduleRender=e,this.packCanvas=document.createElement("canvas"),this.packCanvas.width=Ot,this.packCanvas.height=Ot,this.packCtx=this.packCanvas.getContext("2d")}return ee(n,[{key:"renderAttachment",value:function(t,e,r){var i=this,o="".concat(t,":").concat(e);if(!(this.cache.has(o)||this.pending.has(o))){var s=this.renderers[e];if(s){var l=s(r);if(l){this.pending.add(o);var u=r.pixelRatio;Promise.resolve(l).then((function(){var d=Wt(_e().m(function c(h){var f;return _e().w(function(g){for(;;)switch(g.n){case 0:if(i.pending.has(o)){g.n=1;break}return g.a(2);case 1:if(i.pending.delete(o),h){g.n=2;break}return g.a(2);case 2:return g.n=3,ff(h,u);case 3:if(f=g.v,!(!f||f.width===0||f.height===0)){g.n=4;break}return g.a(2);case 4:i.cache.set(o,{image:f,width:f.width,height:f.height}),i.dirty=!0,i.scheduleRender();case 5:return g.a(2)}},c)}));return function(c){return d.apply(this,arguments)}})())}}}}},{key:"regenerateAtlas",value:function(){if(this.dirty){this.dirty=!1;var t=[];if(this.cache.forEach(function(u,d){t.push({key:d,width:u.width,height:u.height,draw:function(h,f,g){h.drawImage(u.image,f,g)}})}),t.length===0){this.atlas={},this.deleteGLTexture();return}var e={x:0,y:0,rowHeight:0,maxRowWidth:0};this.packCtx.clearRect(0,0,Ot,Ot);var r=es(t,this.packCtx,e),i=r.atlas,o=r.remaining;this.atlas=i,o.length>0&&console.warn("Sigma: ".concat(o.length," label attachment(s) could not fit in the ").concat(Ot,"x").concat(Ot," atlas and will not be rendered.")),this.deleteGLTexture();var s=this.gl,l=s.createTexture();s.activeTexture(s.TEXTURE0+gn),s.bindTexture(s.TEXTURE_2D,l),s.pixelStorei(s.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!0),s.texImage2D(s.TEXTURE_2D,0,s.RGBA,s.RGBA,s.UNSIGNED_BYTE,this.packCanvas),s.pixelStorei(s.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),s.texParameteri(s.TEXTURE_2D,s.TEXTURE_MIN_FILTER,s.LINEAR),s.texParameteri(s.TEXTURE_2D,s.TEXTURE_MAG_FILTER,s.LINEAR),s.texParameteri(s.TEXTURE_2D,s.TEXTURE_WRAP_S,s.CLAMP_TO_EDGE),s.texParameteri(s.TEXTURE_2D,s.TEXTURE_WRAP_T,s.CLAMP_TO_EDGE),this.glTexture=l}}},{key:"bindTexture",value:function(t){if(this.glTexture){var e=this.gl;e.activeTexture(e.TEXTURE0+t),e.bindTexture(e.TEXTURE_2D,this.glTexture)}}},{key:"getEntry",value:function(t,e){var r="".concat(t,":").concat(e);return this.atlas[r]||null}},{key:"invalidateNode",value:function(t){var e="".concat(t,":"),r=z(this.cache.keys()),i;try{for(r.s();!(i=r.n()).done;){var o=i.value;o.startsWith(e)&&(this.cache.delete(o),this.dirty=!0)}}catch(d){r.e(d)}finally{r.f()}var s=z(this.pending),l;try{for(s.s();!(l=s.n()).done;){var u=l.value;u.startsWith(e)&&this.pending.delete(u)}}catch(d){s.e(d)}finally{s.f()}}},{key:"restore",value:function(){this.glTexture=null,this.dirty=!0}},{key:"clear",value:function(){this.cache.clear(),this.pending.clear(),this.atlas={},this.dirty=!0,this.deleteGLTexture()}},{key:"kill",value:function(){this.clear(),this.packCanvas=null,this.packCtx=null,this.gl=null}},{key:"deleteGLTexture",value:function(){this.glTexture&&(this.gl.deleteTexture(this.glTexture),this.glTexture=null)}}])})(),Dr=(function(){function n(a){J(this,n),A(this,"buckets",new Map),A(this,"keyDepth",new Map);var t=z(a),e;try{for(t.s();!(e=t.n()).done;){var r=e.value;this.buckets.set(r,new Set)}}catch(i){t.e(i)}finally{t.f()}}return ee(n,[{key:"has",value:function(t){return this.keyDepth.has(t)}},{key:"getBucket",value:function(t){return this.buckets.get(t)}},{key:"set",value:function(t,e){var r,i=this.keyDepth.get(t);if(i!==e){var o=this.buckets.get(e);if(!o)throw new Error('Sigma: "'.concat(e,'" is not a declared depth layer'));i!==void 0&&((r=this.buckets.get(i))===null||r===void 0||r.delete(t)),o.add(t),this.keyDepth.set(t,e)}}},{key:"remove",value:function(t){var e=this.keyDepth.get(t);e!==void 0&&(this.buckets.get(e).delete(t),this.keyDepth.delete(t))}},{key:"clearAll",value:function(){var t=z(this.buckets.values()),e;try{for(t.s();!(e=t.n()).done;){var r=e.value;r.clear()}}catch(i){t.e(i)}finally{t.f()}this.keyDepth.clear()}},{key:"getSorted",value:function(t,e){var r=this.buckets.get(t);return!r||r.size===0?[]:q(r).sort(function(i,o){return e(i)-e(o)})}}])})(),is=(function(n){function a(t,e){return J(this,a),le(this,a,[t,2,e])}return ue(a,n),ee(a,[{key:"updateNode",value:function(e,r,i,o,s,l,u,d){var c=this.indexMap.get(e);if(c===void 0)throw new Error('Node "'.concat(e,'" not allocated in NodeDataTexture'));var h=Je(d),f=re(h,4),g=f[0],m=f[1],v=f[2],p=f[3],b=c*2*4;this.data[b]=r,this.data[b+1]=i,this.data[b+2]=o,this.data[b+3]=s,this.data[b+4]=l,this.data[b+5]=u,this.data[b+6]=g*65536+m*256+v,this.data[b+7]=p/255,this.markDirty(c)}}])})(la),gf=1024,pf=1.5,Lr=(function(){function n(a,t){var e;if(J(this,n),A(this,"texture",null),A(this,"framebuffer",null),!a.getExtension("EXT_color_buffer_float"))throw new Error("sigma: EXT_color_buffer_float is required for label/edge placement but is unavailable in this WebGL2 context.");this.gl=a,this.maxTextureSize=a.getParameter(a.MAX_TEXTURE_SIZE),this.channels=t.channels,this.capacity=this.roundUpToPowerOfTwo((e=t.initialCapacity)!==null&&e!==void 0?e:gf);var r=this.computeDimensions(this.capacity);this.textureWidth=r.width,this.textureHeight=r.height,this.create()}return ee(n,[{key:"roundUpToPowerOfTwo",value:function(t){return Math.pow(2,Math.ceil(Math.log2(Math.max(1,t))))}},{key:"computeDimensions",value:function(t){var e=Math.min(t,this.maxTextureSize),r=Math.ceil(t/e);return{width:e,height:r}}},{key:"create",value:function(){var t=this.gl,e=this.channels===1?t.R32F:t.RGBA32F,r=this.channels===1?t.RED:t.RGBA;if(this.texture=t.createTexture(),t.activeTexture(t.TEXTURE0),t.bindTexture(t.TEXTURE_2D,this.texture),t.texImage2D(t.TEXTURE_2D,0,e,this.textureWidth,this.textureHeight,0,r,t.FLOAT,null),t.texParameteri(t.TEXTURE_2D,t.TEXTURE_MIN_FILTER,t.NEAREST),t.texParameteri(t.TEXTURE_2D,t.TEXTURE_MAG_FILTER,t.NEAREST),t.texParameteri(t.TEXTURE_2D,t.TEXTURE_WRAP_S,t.CLAMP_TO_EDGE),t.texParameteri(t.TEXTURE_2D,t.TEXTURE_WRAP_T,t.CLAMP_TO_EDGE),this.framebuffer=t.createFramebuffer(),t.bindFramebuffer(t.FRAMEBUFFER,this.framebuffer),t.framebufferTexture2D(t.FRAMEBUFFER,t.COLOR_ATTACHMENT0,t.TEXTURE_2D,this.texture,0),t.checkFramebufferStatus(t.FRAMEBUFFER)!==t.FRAMEBUFFER_COMPLETE)throw new Error("sigma: float framebuffer for frame-pass placement is incomplete.");t.bindFramebuffer(t.FRAMEBUFFER,null),t.bindTexture(t.TEXTURE_2D,null)}},{key:"ensureCapacity",value:function(t){if(!(t<=this.capacity)){var e=this.gl;this.capacity=this.roundUpToPowerOfTwo(Math.ceil(t*pf));var r=this.computeDimensions(this.capacity);this.textureWidth=r.width,this.textureHeight=r.height,this.texture&&e.deleteTexture(this.texture),this.framebuffer&&e.deleteFramebuffer(this.framebuffer),this.create()}}},{key:"bindAsRenderTarget",value:function(){var t=this.gl;t.bindFramebuffer(t.FRAMEBUFFER,this.framebuffer),t.viewport(0,0,this.textureWidth,this.textureHeight)}},{key:"bind",value:function(t){var e=this.gl;e.activeTexture(e.TEXTURE0+t),e.bindTexture(e.TEXTURE_2D,this.texture)}},{key:"getTexture",value:function(){return this.texture}},{key:"getTextureWidth",value:function(){return this.textureWidth}},{key:"getTextureHeight",value:function(){return this.textureHeight}},{key:"restore",value:function(){this.gl.getExtension("EXT_color_buffer_float"),this.create()}},{key:"kill",value:function(){var t=this.gl;this.texture&&(t.deleteTexture(this.texture),this.texture=null),this.framebuffer&&(t.deleteFramebuffer(this.framebuffer),this.framebuffer=null)}}])})(),os=(function(n){function a(t,e){return J(this,a),le(this,a,[t,2,e])}return ue(a,n),ee(a,[{key:"updateEdge",value:function(e,r,i,o,s,l){var u=arguments.length>6&&arguments[6]!==void 0?arguments[6]:0,d=arguments.length>7&&arguments[7]!==void 0?arguments[7]:0,c=arguments.length>8&&arguments[8]!==void 0?arguments[8]:0,h=this.indexMap.get(e);if(h===void 0)throw new Error('Edge "'.concat(e,'" not allocated in EdgeDataTexture'));var f=h*this.TEXELS_PER_ITEM*4;this.data[f+0]=r,this.data[f+1]=i,this.data[f+2]=o,this.data[f+3]=0,this.data[f+4]=s,this.data[f+5]=l,this.data[f+6]=u,this.data[f+7]=(d&15)<<4|c&15,this.markDirty(h)}}])})(la);var Im=it(_t()),Nm=it(ur());function vf(n,a){if(n==null)return{};var t={};for(var e in n)if({}.hasOwnProperty.call(n,e)){if(a.indexOf(e)!==-1)continue;t[e]=n[e]}return t}function ss(n,a){if(n==null)return{};var t,e,r=vf(n,a);if(Object.getOwnPropertySymbols){var i=Object.getOwnPropertySymbols(n);for(e=0;e<i.length;e++)t=i[e],a.indexOf(t)===-1&&{}.propertyIsEnumerable.call(n,t)&&(r[t]=n[t])}return r}var mf=["factor"],bf=["factor"],ls=1.5,kr={x:.5,y:.5,angle:0,ratio:1},us=(function(n){function a(){var t;J(this,a);for(var e=arguments.length,r=new Array(e),i=0;i<e;i++)r[i]=arguments[i];return t=le(this,a,[].concat(r)),A(t,"minRatio",null),A(t,"maxRatio",null),A(t,"enabled",!0),A(t,"enabledZooming",!0),A(t,"enabledPanning",!0),A(t,"enabledRotation",!0),A(t,"constrainState",null),A(t,"state",U({},kr)),A(t,"previousState",U({},kr)),A(t,"nextFrame",null),A(t,"currentAnimationFrom",null),A(t,"currentAnimationTo",null),A(t,"animationCallback",null),t}return ue(a,n),ee(a,[{key:"x",get:function(){return this.state.x}},{key:"y",get:function(){return this.state.y}},{key:"angle",get:function(){return this.state.angle}},{key:"ratio",get:function(){return this.state.ratio}},{key:"getState",value:function(){return U({},this.state)}},{key:"getPreviousState",value:function(){return U({},this.previousState)}},{key:"getBoundedRatio",value:function(e){var r=e;return typeof this.minRatio=="number"&&(r=Math.max(r,this.minRatio)),typeof this.maxRatio=="number"&&(r=Math.min(r,this.maxRatio)),r}},{key:"validateState",value:function(e){var r=this.getState();return this.enabledPanning&&typeof e.x=="number"&&(r.x=e.x),this.enabledPanning&&typeof e.y=="number"&&(r.y=e.y),this.enabledZooming&&typeof e.ratio=="number"&&(r.ratio=this.getBoundedRatio(e.ratio)),this.enabledRotation&&typeof e.angle=="number"&&(r.angle=e.angle),this.constrainState?this.constrainState(r):r}},{key:"isAnimating",value:function(){return this.nextFrame!==null}},{key:"setState",value:function(e){if(!this.enabled)return this;var r=this.validateState(e);return fo(this.state,r)?this:(this.previousState=this.state,this.state=r,this.emit("updated",this.getState()),this)}},{key:"updateState",value:function(e){return this.setState(e(this.getState())),this}},{key:"animate",value:function(e,r){var i=this;return this.enabled?new Promise(function(o){return i.runAnimation(e,U(U({},vo),r),o)}):Promise.resolve()}},{key:"cancelAnimation",value:function(){return this.nextFrame!==null&&(cancelAnimationFrame(this.nextFrame),this.nextFrame=null),this.resolveAnimation(),this.emitAnimationEnd(!1),this}},{key:"zoomIn",value:function(){var e=arguments.length>0&&arguments[0]!==void 0?arguments[0]:{},r=e.factor,i=r===void 0?ls:r,o=ss(e,mf);return this.animate({ratio:this.ratio/i},o)}},{key:"zoomOut",value:function(){var e=arguments.length>0&&arguments[0]!==void 0?arguments[0]:{},r=e.factor,i=r===void 0?ls:r,o=ss(e,bf);return this.animate({ratio:this.ratio*i},o)}},{key:"reset",value:function(e){return this.animate(kr,e)}},{key:"runAnimation",value:function(e,r,i){var o=this,s=Hn(r.easing),l=Date.now(),u=this.getState(),d=this.validateState(e),c=function(){if(!o.enabled){o.cancelAnimation();return}var f=r.duration>0?(Date.now()-l)/r.duration:1;if(f>=1){o.nextFrame=null,o.setState(d),o.resolveAnimation(),o.emitAnimationEnd(!0);return}var g=s(f);o.setState({x:u.x+(d.x-u.x)*g,y:u.y+(d.y-u.y)*g,angle:u.angle+(d.angle-u.angle)*g,ratio:u.ratio+(d.ratio-u.ratio)*g}),o.nextFrame=requestAnimationFrame(c)};this.cancelAnimation(),this.currentAnimationFrom=u,this.currentAnimationTo=d,this.animationCallback=i,this.emit("animationStart",{from:u,to:d}),c()}},{key:"resolveAnimation",value:function(){var e=this.animationCallback;this.animationCallback=null,e&&e()}},{key:"emitAnimationEnd",value:function(e){var r=this.currentAnimationFrom,i=this.currentAnimationTo;!r||!i||(this.currentAnimationFrom=null,this.currentAnimationTo=null,this.emit("animationEnd",{from:r,to:i,completed:e}))}}],[{key:"from",value:function(e){var r=new a;return r.setState(e)}}])})(rn);function Te(n,a){var t=a.getBoundingClientRect();return{x:n.clientX-t.left,y:n.clientY-t.top}}function Ge(n,a){var t=U(U({},Te(n,a)),{},{sigmaDefaultPrevented:!1,preventSigmaDefault:function(){t.sigmaDefaultPrevented=!0},original:n});return t}function ht(n){var a="x"in n?n:U(U({},n.touches[0]||n.previousTouches[0]),{},{original:n.original,sigmaDefaultPrevented:n.sigmaDefaultPrevented,preventSigmaDefault:function(){n.sigmaDefaultPrevented=!0,a.sigmaDefaultPrevented=!0}});return a}function yf(n,a){var t=Ge(n,a);return t.delta=As(n),t}var xf=2;function va(n){for(var a=[],t=0,e=Math.min(n.length,xf);t<e;t++)a.push(n[t]);return a}function vn(n,a,t){var e={touches:va(n.touches).map(function(r){return Te(r,t)}),previousTouches:a.map(function(r){return Te(r,t)}),sigmaDefaultPrevented:!1,preventSigmaDefault:function(){e.sigmaDefaultPrevented=!0},original:n};return e}function As(n){if(typeof n.deltaY<"u")return n.deltaY*-3/360;if(typeof n.detail<"u")return n.detail/-9;throw new Error("Captor: could not extract delta from event.")}var ws=(function(n){function a(t,e){var r;return J(this,a),r=le(this,a),r.container=t,r.renderer=e,r}return ue(a,n),ee(a)})(rn),_f=["doubleClickTimeout","doubleClickZoomingDuration","doubleClickZoomingRatio","dragTimeout","draggedEventsTolerance","enableCameraMouseRotation","gestureTarget","inertiaDuration","inertiaRatio","zoomDuration","zoomingRatio"],Tf=_f.reduce(function(n,a){return U(U({},n),{},A({},a,Qn[a]))},{});function mn(n){return n instanceof PointerEvent&&n.pointerType==="touch"}var Sf=(function(n){function a(t,e){var r;return J(this,a),r=le(this,a,[t,e]),A(r,"enabled",!0),A(r,"draggedEvents",0),A(r,"downStartTime",null),A(r,"lastMouseX",null),A(r,"lastMouseY",null),A(r,"isMouseDown",!1),A(r,"isMoving",!1),A(r,"isPanningStage",!1),A(r,"movingTimeout",null),A(r,"startCameraState",null),A(r,"clicks",0),A(r,"doubleClickTimeout",null),A(r,"isRightMouseDown",!1),A(r,"startRotationAngle",null),A(r,"startCameraAngle",null),A(r,"currentWheelDirection",0),A(r,"lastWheelAnimationId",0),A(r,"settings",Tf),r.handleRightClick=r.handleRightClick.bind(r),r.handleDown=r.handleDown.bind(r),r.handleUp=r.handleUp.bind(r),r.handleMove=r.handleMove.bind(r),r.handleWheel=r.handleWheel.bind(r),r.handleLeave=r.handleLeave.bind(r),r.handleEnter=r.handleEnter.bind(r),t.addEventListener("contextmenu",r.handleRightClick,{capture:!1}),t.addEventListener("pointerdown",r.handleDown,{capture:!1}),t.addEventListener("wheel",r.handleWheel,{capture:!1,passive:!1}),t.addEventListener("pointerleave",r.handleLeave,{capture:!1}),t.addEventListener("pointerenter",r.handleEnter,{capture:!1}),document.addEventListener("pointermove",r.handleMove,{capture:!1}),document.addEventListener("pointerup",r.handleUp,{capture:!1}),r}return ue(a,n),ee(a,[{key:"kill",value:function(){var e=this.container;e.removeEventListener("contextmenu",this.handleRightClick),e.removeEventListener("pointerdown",this.handleDown),e.removeEventListener("wheel",this.handleWheel),e.removeEventListener("pointerleave",this.handleLeave),e.removeEventListener("pointerenter",this.handleEnter),document.removeEventListener("pointermove",this.handleMove),document.removeEventListener("pointerup",this.handleUp)}},{key:"handleClick",value:function(e){var r=this;if(this.enabled){if(this.clicks++,this.clicks===2)return this.clicks=0,typeof this.doubleClickTimeout=="number"&&(clearTimeout(this.doubleClickTimeout),this.doubleClickTimeout=null),this.handleDoubleClick(e);setTimeout(function(){r.clicks=0,r.doubleClickTimeout=null},this.settings.doubleClickTimeout),this.draggedEvents<this.settings.draggedEventsTolerance&&this.emit("click",Ge(e,this.container))}}},{key:"handleRightClick",value:function(e){this.enabled&&(this.settings.enableCameraMouseRotation&&e.preventDefault(),this.emit("rightClick",Ge(e,this.container)))}},{key:"handleDoubleClick",value:function(e){if(this.enabled){e.preventDefault(),e.stopPropagation();var r=Ge(e,this.container);if(this.emit("doubleClick",r),!r.sigmaDefaultPrevented){var i=this.renderer.getCamera(),o=i.getBoundedRatio(i.getState().ratio/this.settings.doubleClickZoomingRatio);i.animate(this.renderer.getViewportZoomedState(Te(e,this.container),o),{easing:"quadraticInOut",duration:this.settings.doubleClickZoomingDuration})}}}},{key:"handleDown",value:function(e){if(!(!this.enabled||mn(e))){if(e.button===0){this.startCameraState=this.renderer.getCamera().getState();var r=Te(e,this.container),i=r.x,o=r.y;this.lastMouseX=i,this.lastMouseY=o,this.draggedEvents=0,this.downStartTime=Date.now(),this.isMouseDown=!0}if(e.button===2&&this.settings.enableCameraMouseRotation){var s=Te(e,this.container),l=s.x,u=s.y,d=this.container.offsetWidth/2,c=this.container.offsetHeight/2;this.startRotationAngle=Math.atan2(u-c,l-d),this.startCameraAngle=this.renderer.getCamera().getState().angle,this.isRightMouseDown=!0}this.emit("mousedown",Ge(e,this.container))}}},{key:"handleUp",value:function(e){var r=this;if(!(!this.enabled||mn(e)||!this.isMouseDown&&!this.isRightMouseDown)){if(this.isRightMouseDown){this.isRightMouseDown=!1,this.startRotationAngle=null,this.startCameraAngle=null,this.emit("mouseup",Ge(e,this.container));return}var i=this.renderer.getCamera();this.isMouseDown=!1,this.isPanningStage&&(this.isPanningStage=!1,this.renderer._setPanning(!1)),typeof this.movingTimeout=="number"&&(clearTimeout(this.movingTimeout),this.movingTimeout=null);var o=Te(e,this.container),s=o.x,l=o.y,u=i.getState(),d=i.getPreviousState();this.isMoving?i.animate({x:u.x+this.settings.inertiaRatio*(u.x-d.x),y:u.y+this.settings.inertiaRatio*(u.y-d.y)},{duration:this.settings.inertiaDuration,easing:"quadraticOut"}):(this.lastMouseX!==s||this.lastMouseY!==l)&&i.setState({x:u.x,y:u.y}),this.isMoving=!1,setTimeout(function(){var c=r.draggedEvents>0;r.draggedEvents=0;var h=r.renderer.getSetting("hideEdgesOnMove")||r.renderer.getSetting("hideLabelsOnMove");c&&h&&r.renderer.refresh()},0),this.emit("mouseup",Ge(e,this.container)),(e.target===this.container||e.composedPath()[0]===this.container)&&this.handleClick(e)}}},{key:"handleMove",value:function(e){var r=this;if(!(!this.enabled||mn(e))){var i=Ge(e,this.container);if(this.emit("mousemovebody",i),(e.target===this.container||e.composedPath()[0]===this.container)&&this.emit("mousemove",i),this.isMouseDown&&this.draggedEvents++,!i.sigmaDefaultPrevented){if(this.isMouseDown){this.isMoving=!0,typeof this.movingTimeout=="number"&&clearTimeout(this.movingTimeout),this.movingTimeout=window.setTimeout(function(){r.movingTimeout=null,r.isMoving=!1},this.settings.dragTimeout);var o=this.renderer.getCamera(),s=Te(e,this.container),l=s.x,u=s.y,d=this.renderer.viewportToFramedGraph({x:this.lastMouseX,y:this.lastMouseY}),c=this.renderer.viewportToFramedGraph({x:l,y:u}),h=d.x-c.x,f=d.y-c.y,g=o.getState(),m=g.x+h,v=g.y+f;this.isPanningStage||(this.isPanningStage=!0,this.renderer._setPanning(!0)),o.setState({x:m,y:v}),this.lastMouseX=l,this.lastMouseY=u,e.preventDefault(),e.stopPropagation()}if(this.isRightMouseDown){var p=Te(e,this.container),b=p.x,y=p.y,_=this.container.offsetWidth/2,x=this.container.offsetHeight/2,T=Math.atan2(y-x,b-_),w=T-this.startRotationAngle,S=this.renderer.getCamera();S.setState({angle:this.startCameraAngle+w}),e.preventDefault(),e.stopPropagation()}}}}},{key:"handleLeave",value:function(e){mn(e)||this.emit("mouseleave",Ge(e,this.container))}},{key:"handleEnter",value:function(e){mn(e)||this.emit("mouseenter",Ge(e,this.container))}},{key:"handleWheel",value:function(e){var r=this,i=this.renderer.getCamera();if(!(!this.enabled||!i.enabledZooming)){var o=yf(e,this.container);if(this.emit("wheel",o),!o.sigmaDefaultPrevented){var s=this.settings.gestureTarget;if(s!=="page"){if(s==="shared"&&!e.ctrlKey&&!e.metaKey){this.renderer._showGestureHint("wheel");return}var l=As(e);if(l){e.preventDefault(),e.stopPropagation();var u=i.getState().ratio,d=l>0?1/this.settings.zoomingRatio:this.settings.zoomingRatio,c=i.getBoundedRatio(u*d),h=l>0?1:-1,f=Date.now();if(u!==c&&!(this.currentWheelDirection===h&&this.lastWheelTriggerTime&&f-this.lastWheelTriggerTime<this.settings.zoomDuration/5)){var g=++this.lastWheelAnimationId;i.animate(this.renderer.getViewportZoomedState(Te(e,this.container),c),{easing:"quadraticOut",duration:this.settings.zoomDuration}).then(function(){r.lastWheelAnimationId===g&&(r.currentWheelDirection=0)}),this.currentWheelDirection=h,this.lastWheelTriggerTime=f}}}}}}},{key:"setSettings",value:function(e){this.settings=e}}])})(ws),Ef=["dragTimeout","gestureTarget","inertiaDuration","inertiaRatio","doubleClickTimeout","doubleClickZoomingRatio","doubleClickZoomingDuration","tapMoveTolerance"],Af=Ef.reduce(function(n,a){return U(U({},n),{},A({},a,Qn[a]))},{}),wf=(function(n){function a(t,e){var r;return J(this,a),r=le(this,a,[t,e]),A(r,"enabled",!0),A(r,"isMoving",!1),A(r,"hasMoved",!1),A(r,"isPanningStage",!1),A(r,"isZoomingStage",!1),A(r,"touchMode",0),A(r,"startTouchesPositions",[]),A(r,"lastTouches",[]),A(r,"lastTap",null),A(r,"settings",Af),r.handleStart=r.handleStart.bind(r),r.handleLeave=r.handleLeave.bind(r),r.handleMove=r.handleMove.bind(r),t.addEventListener("touchstart",r.handleStart,{capture:!1}),t.addEventListener("touchcancel",r.handleLeave,{capture:!1}),document.addEventListener("touchend",r.handleLeave,{capture:!1,passive:!1}),document.addEventListener("touchmove",r.handleMove,{capture:!1,passive:!1}),r}return ue(a,n),ee(a,[{key:"kill",value:function(){var e=this.container;e.removeEventListener("touchstart",this.handleStart),e.removeEventListener("touchcancel",this.handleLeave),document.removeEventListener("touchend",this.handleLeave),document.removeEventListener("touchmove",this.handleMove)}},{key:"getDimensions",value:function(){return{width:this.container.offsetWidth,height:this.container.offsetHeight}}},{key:"doesCapture",value:function(e){var r=this.settings.gestureTarget;return r==="graph"?!0:r==="page"?!1:e>=2}},{key:"syncStageFlags",value:function(){var e=this.touchMode===1&&this.hasMoved,r=this.touchMode===2;e!==this.isPanningStage&&(this.isPanningStage=e,this.renderer._setPanning(e)),r!==this.isZoomingStage&&(this.isZoomingStage=r,this.renderer._setZooming(r))}},{key:"handleStart",value:function(e){var r=this;if(this.enabled){var i=va(e.touches);if(this.touchMode=i.length,this.startCameraState=this.renderer.getCamera().getState(),this.startTouchesPositions=i.map(function(f){return Te(f,r.container)}),this.touchMode===2){var o=re(this.startTouchesPositions,2),s=o[0],l=s.x,u=s.y,d=o[1],c=d.x,h=d.y;this.startTouchesAngle=Math.atan2(h-u,c-l),this.startTouchesDistance=Math.sqrt(Math.pow(c-l,2)+Math.pow(h-u,2))}this.syncStageFlags(),this.emit("touchdown",vn(e,this.lastTouches,this.container)),this.lastTouches=i,this.lastTouchesPositions=this.startTouchesPositions,e.cancelable&&(this.doesCapture(e.touches.length)||this.renderer._hasNodeDrag())&&e.preventDefault()}}},{key:"handleLeave",value:function(e){if(!(!this.enabled||!this.startTouchesPositions.length)){switch(e.cancelable&&this.doesCapture(this.touchMode)&&e.preventDefault(),this.movingTimeout&&(this.isMoving=!1,clearTimeout(this.movingTimeout)),this.touchMode){case 2:if(e.touches.length===1){this.handleStart(e);break}case 1:if(this.isMoving){var r=this.renderer.getCamera(),i=r.getState(),o=r.getPreviousState();r.animate({x:i.x+this.settings.inertiaRatio*(i.x-o.x),y:i.y+this.settings.inertiaRatio*(i.y-o.y)},{duration:this.settings.inertiaDuration,easing:"quadraticOut"})}this.hasMoved=!1,this.isMoving=!1,this.touchMode=0;break}if(this.syncStageFlags(),this.emit("touchup",vn(e,this.lastTouches,this.container)),!e.touches.length){var s=Te(this.lastTouches[0],this.container),l=this.startTouchesPositions[0],u=Math.pow(s.x-l.x,2)+Math.pow(s.y-l.y,2);if(!e.touches.length&&u<Math.pow(this.settings.tapMoveTolerance,2))if(this.lastTap&&Date.now()-this.lastTap.time<this.settings.doubleClickTimeout){var d=vn(e,this.lastTouches,this.container);if(this.emit("doubletap",d),this.lastTap=null,!d.sigmaDefaultPrevented&&this.settings.gestureTarget!=="page"){var c=this.renderer.getCamera(),h=c.getBoundedRatio(c.getState().ratio/this.settings.doubleClickZoomingRatio);c.animate(this.renderer.getViewportZoomedState(s,h),{easing:"quadraticInOut",duration:this.settings.doubleClickZoomingDuration})}}else{var f=vn(e,this.lastTouches,this.container);this.emit("tap",f),this.lastTap={time:Date.now(),position:f.touches[0]||f.previousTouches[0]}}}this.lastTouches=va(e.touches),this.startTouchesPositions=[]}}},{key:"handleMove",value:function(e){var r=this;if(!(!this.enabled||!this.startTouchesPositions.length)){var i=this.doesCapture(e.touches.length);i&&e.preventDefault();var o=va(e.touches),s=o.map(function(W){return Te(W,r.container)}),l=this.lastTouches;this.lastTouches=o,this.lastTouchesPositions=s;var u=vn(e,l,this.container);if(this.emit("touchmove",u),!u.sigmaDefaultPrevented&&(this.hasMoved||(this.hasMoved=s.some(function(W,Z){var j=r.startTouchesPositions[Z];return j&&(W.x!==j.x||W.y!==j.y)})),!!this.hasMoved)){if(!i){this.settings.gestureTarget==="shared"&&this.renderer._showGestureHint("touch");return}this.isMoving=!0,this.syncStageFlags(),this.movingTimeout&&clearTimeout(this.movingTimeout),this.movingTimeout=window.setTimeout(function(){r.isMoving=!1},this.settings.dragTimeout);var d=this.renderer.getCamera(),c=this.startCameraState,h=this.renderer.getSetting("stagePadding");switch(this.touchMode){case 1:{var f=this.renderer.viewportToFramedGraph((this.startTouchesPositions||[])[0]),g=f.x,m=f.y,v=this.renderer.viewportToFramedGraph(s[0]),p=v.x,b=v.y;d.setState({x:c.x+g-p,y:c.y+m-b});break}case 2:{var y={x:.5,y:.5,angle:0,ratio:1},_=s[0],x=_.x,T=_.y,w=s[1],S=w.x,D=w.y,k=Math.atan2(D-T,S-x)-this.startTouchesAngle,R=Math.hypot(D-T,S-x)/this.startTouchesDistance,E=d.getBoundedRatio(c.ratio/R);y.ratio=E,y.angle=c.angle+k;var C=this.getDimensions(),L=this.renderer.viewportToFramedGraph((this.startTouchesPositions||[])[0],{cameraState:c}),I=Math.min(C.width,C.height)-2*h,M=I/C.width,N=I/C.height,F=E/I,P=x-I/2/M,G=T-I/2/N,V=Ba({x:P,y:G},y.angle);P=V.x,G=V.y,y.x=L.x-P*F,y.y=L.y+G*F,d.setState(y);break}}}}}},{key:"setSettings",value:function(e){this.settings=e}}])})(ws),Rf=(function(){function n(a,t,e,r){J(this,n),A(this,"pendingNode",null),A(this,"session",null),this.graph=a,this.viewportToGraph=t,this.setNodesState=e,this.emit=r}return ee(n,[{key:"start",value:function(t,e,r,i,o){var s=r(t),l=!1;if(this.emit("nodeDragStart",{node:t,allDraggedNodes:s,event:e,preventSigmaDefault:function(){l=!0}}),l)return!1;var u=new Map,d=z(s),c;try{for(d.s();!(c=d.n()).done;){var h=c.value;u.set(h,{x:this.graph.getNodeAttribute(h,i),y:this.graph.getNodeAttribute(h,o)})}}catch(f){d.e(f)}finally{d.f()}return this.session={node:t,allNodes:s,startPosition:this.viewportToGraph(e),startNodePositions:u,xAttr:i,yAttr:o},this.setNodesState(s,{isDragged:!0}),!0}},{key:"applyMove",value:function(t,e){var r=this.session,i=r.allNodes,o=r.startNodePositions,s=r.startPosition,l=r.xAttr,u=r.yAttr,d=this.viewportToGraph(t),c={x:d.x-s.x,y:d.y-s.y},h=z(i),f;try{for(h.s();!(f=h.n()).done;){var g=f.value,m=o.get(g);if(!(!m||!this.graph.hasNode(g))){var v={x:m.x+c.x,y:m.y+c.y};e?this.graph.mergeNodeAttributes(g,e(v,g)):(this.graph.setNodeAttribute(g,l,v.x),this.graph.setNodeAttribute(g,u,v.y))}}}catch(p){h.e(p)}finally{h.f()}}},{key:"end",value:function(){if(this.pendingNode=null,!this.session)return null;var t=this.session,e=t.node,r=t.allNodes;return this.setNodesState(r,{isDragged:!1}),this.session=null,{node:e,allNodes:r}}},{key:"removeNode",value:function(t){t===this.pendingNode&&(this.pendingNode=null),this.session&&(this.session.node===t?(this.setNodesState(this.session.allNodes,{isDragged:!1}),this.session=null):this.session.allNodes.includes(t)&&(this.session.allNodes=this.session.allNodes.filter(function(e){return e!==t}),this.session.startNodePositions.delete(t)))}},{key:"clear",value:function(){this.pendingNode=null,this.session=null}}])})();function ds(n,a){return n<a?"".concat(n,"\0").concat(a):"".concat(a,"\0").concat(n)}var Df=(function(){function n(a,t){J(this,n),A(this,"groups",new Map),A(this,"edgeToGroupKey",new Map),this.graph=a,this.onGroupChanged=t}return ee(n,[{key:"getGroupKey",value:function(t){return ds(this.graph.source(t),this.graph.target(t))}},{key:"sortGroup",value:function(t,e){var r=this,i=e.split("\0")[0];t.sort(function(o,s){var l=r.graph.source(o)===i||!r.graph.isDirected(o)?0:1,u=r.graph.source(s)===i||!r.graph.isDirected(s)?0:1;return l-u})}},{key:"register",value:function(t){var e=this.getGroupKey(t),r=this.groups.get(e);r||(r=[],this.groups.set(e,r)),r.includes(t)||r.push(t),this.edgeToGroupKey.set(t,e),r.length>1&&this.sortGroup(r,e),this.onGroupChanged(r,r.length)}},{key:"unregister",value:function(t){var e=this.edgeToGroupKey.get(t);if(e){this.edgeToGroupKey.delete(t);var r=this.groups.get(e);if(r){var i=r.indexOf(t);i!==-1&&r.splice(i,1),r.length===0?this.groups.delete(e):this.onGroupChanged(r,r.length)}}}},{key:"getGroup",value:function(t){var e,r=this.edgeToGroupKey.get(t);return r?(e=this.groups.get(r))!==null&&e!==void 0?e:[]:[]}},{key:"getSiblings",value:function(t){return this.getGroup(t).filter(function(e){return e!==t})}},{key:"rebuild",value:function(){var t=this;this.groups.clear(),this.edgeToGroupKey.clear(),this.graph.forEachEdge(function(l,u,d,c){var h=ds(d,c),f=t.groups.get(h);f||(f=[],t.groups.set(h,f)),f.push(l),t.edgeToGroupKey.set(l,h)});var e=z(this.groups),r;try{for(e.s();!(r=e.n()).done;){var i=re(r.value,2),o=i[0],s=i[1];s.length>1&&this.sortGroup(s,o),this.onGroupChanged(s,s.length)}}catch(l){e.e(l)}finally{e.f()}}},{key:"clear",value:function(){this.groups.clear(),this.edgeToGroupKey.clear()}}])})();function cs(n,a){var t;if(n===!1||n==="extend"||n==="separate")return n;var e=n[a];return e!==void 0?e:(t=n.default)!==null&&t!==void 0?t:!1}function hs(n){return n===!1?!1:n==="extend"||n==="separate"?!0:Object.values(n).some(function(a){return a==="extend"||a==="separate"})}function fs(n){return n==="separate"?!0:n===!1||n==="extend"?!1:n.default==="separate"?!0:Object.values(n).includes("separate")}var ye={node:{parent:null,eventSuffix:"Node",payloadKey:"node",isEnabled:function(){return!0},writesPickingThisFrame:function(){return!0},setHover:function(a,t,e){return a.setNodeState(t,{isHovered:e})},getCursor:function(a,t){var e;return(e=a.nodeDataCache[t])===null||e===void 0?void 0:e.cursor},isHitValid:function(a,t){var e;return((e=a.nodeDataCache[t])===null||e===void 0?void 0:e.visibility)!=="hidden"}},edge:{parent:null,eventSuffix:"Edge",payloadKey:"edge",isEnabled:function(a){return!!a.settings.enableEdgeEvents},writesPickingThisFrame:function(a){return!!a.settings.enableEdgeEvents},setHover:function(a,t,e){return a.setEdgeState(t,{isHovered:e})},getCursor:function(a,t){var e;return(e=a.edgeDataCache[t])===null||e===void 0?void 0:e.cursor}},nodeLabel:{parent:"node",eventSuffix:"NodeLabel",payloadKey:"node",isEnabled:function(a){return fs(a.settings.nodeLabelEvents)},writesPickingThisFrame:function(a){return hs(a.settings.nodeLabelEvents)},setHover:function(a,t,e){return a.setNodeState(t,{isLabelHovered:e})},getCursor:function(a,t){var e;return(e=a.nodeDataCache[t])===null||e===void 0?void 0:e.labelCursor},resolveForVerb:function(a,t,e){var r=cs(e.settings.nodeLabelEvents,t);return r===!1?null:r==="extend"?{kind:"node",key:a.key}:a}},edgeLabel:{parent:"edge",eventSuffix:"EdgeLabel",payloadKey:"edge",isEnabled:function(a){return fs(a.settings.edgeLabelEvents)},writesPickingThisFrame:function(a){return hs(a.settings.edgeLabelEvents)},setHover:function(a,t,e){return a.setEdgeState(t,{isLabelHovered:e})},getCursor:function(a,t){var e;return(e=a.edgeDataCache[t])===null||e===void 0?void 0:e.labelCursor},resolveForVerb:function(a,t,e){var r=cs(e.settings.edgeLabelEvents,t);return r===!1?null:r==="extend"?{kind:"edge",key:a.key}:a}}},pt=["node","edge","nodeLabel","edgeLabel"];function Lf(){return{lookup:[null],idsByKind:{node:new Map,edge:new Map,nodeLabel:new Map,edgeLabel:new Map},nextId:1}}function gt(n,a,t){var e;return(e=n.idsByKind[a].get(t))!==null&&e!==void 0?e:0}function ga(n,a){var t=z(pt),e;try{for(t.s();!(e=t.n()).done;){var r=e.value;if(r===a||ye[r].parent===a){var i=z(n.idsByKind[r].values()),o;try{for(i.s();!(o=i.n()).done;){var s=o.value;n.lookup[s]=null}}catch(h){i.e(h)}finally{i.f()}n.idsByKind[r]=new Map}}}catch(h){t.e(h)}finally{t.f()}var l=1,u=z(pt),d;try{for(u.s();!(d=u.n()).done;){var c=d.value;if(c===a)break;l+=n.idsByKind[c].size}}catch(h){u.e(h)}finally{u.f()}n.nextId=l}function gs(n,a,t){var e=n.nextId++;return n.idsByKind[a].set(t,e),n.lookup[e]={kind:a,key:t},e}function ps(n,a,t){for(var e=0,r=ma(a);e<r.length;e++){var i=r[e],o=n.idsByKind[i].get(t);o!==void 0&&(n.lookup[o]=null,n.idsByKind[i].delete(t))}}function kf(n,a){var t=z(pt),e;try{for(t.s();!(e=t.n()).done;){var r=e.value;if(ye[r].parent!==null){var i=z(n.idsByKind[r].values()),o;try{for(i.s();!(o=i.n()).done;){var s=o.value;n.lookup[s]=null}}catch(x){i.e(x)}finally{i.f()}n.idsByKind[r]=new Map}}}catch(x){t.e(x)}finally{t.f()}n.nextId=1;var l=z(pt),u;try{for(l.s();!(u=l.n()).done;){var d=u.value;if(ye[d].parent===null){var c=z(n.idsByKind[d].values()),h;try{for(c.s();!(h=c.n()).done;){var f=h.value;f>=n.nextId&&(n.nextId=f+1)}}catch(x){c.e(x)}finally{c.f()}}}}catch(x){l.e(x)}finally{l.f()}var g=z(pt),m;try{for(g.s();!(m=g.n()).done;){var v=m.value,p=ye[v];if(!(p.parent===null||!p.isEnabled(a))){var b=z(n.idsByKind[p.parent].keys()),y;try{for(b.s();!(y=b.n()).done;){var _=y.value;n.idsByKind[v].set(_,n.nextId),n.lookup[n.nextId]={kind:v,key:_},n.nextId++}}catch(x){b.e(x)}finally{b.f()}}}}catch(x){g.e(x)}finally{g.f()}}function Cf(n,a){var t=z(pt),e;try{for(t.s();!(e=t.n()).done;){var r=e.value,i=n[r],o=a[r];if(i!==o){if(i.size!==o.size)return!1;var s=z(i),l;try{for(s.s();!(l=s.n()).done;){var u=re(l.value,2),d=u[0],c=u[1];if(o.get(d)!==c)return!1}}catch(h){s.e(h)}finally{s.f()}}}}catch(h){t.e(h)}finally{t.f()}return!0}function vs(n,a,t){ye[a.kind].setHover(n,a.key,t)}function Pf(n,a){return ye[a.kind].getCursor(n,a.key)}function bn(n,a){return"".concat(a).concat(ye[n].eventSuffix)}function yn(n,a){return U(U({},a),{},A({},ye[n.kind].payloadKey,n.key))}function Ff(n,a,t){var e=ye[a.kind].resolveForVerb;return e?e(a,t,n):a}function If(n,a){var t=ye[a.kind].isHitValid;return t?t(n,a.key):!0}function ma(n){return pt.filter(function(a){return a===n||ye[a].parent===n})}function Rs(n,a,t){return a&&(a=Ff(n,a,t)),a&&!If(n,a)&&(a=null),a}function Cr(n,a,t){var e=t==="wheel"?n.stateManager.hovered:n.getHitAtPosition(a);return Rs(n,e,t)}function Nf(n,a){return!n||!a?n===a:n.kind===a.kind&&n.key===a.key}function Ds(n,a,t){var e={event:t,preventSigmaDefault:function(){return t.preventSigmaDefault()}},r=n.dragManager.session,i=r?{kind:"node",key:r.node}:Rs(n,a,"enter"),o=n.stateManager,s=o.hovered;Nf(s,i)||(s&&(vs(n,s,!1),n.emit(bn(s.kind,"leave"),yn(s,e))),o.setHovered(i),i&&(vs(n,i,!0),n.emit(bn(i.kind,"enter"),yn(i,e))),n.updateContainerCursor())}function Mf(n,a,t,e){e.handleResize=function(){return n.scheduleRefresh()},window.addEventListener("resize",e.handleResize),e.handleMove=function(i){n.hoverResolver.pointerMoved(ht(i))},e.handleMoveBody=function(i){var o=ht(i),s=n.dragManager;if(s.pendingNode&&!s.session){var l=n.nodeStyleAnalysis,u=l.xAttribute,d=l.yAttribute,c=n.settings;s.start(s.pendingNode,o,c.getDraggedNodes,u||"x",d||"y"),s.pendingNode=null}s.session&&(s.applyMove(o,n.settings.dragPositionToAttributes),n.emit("nodeDrag",{node:s.session.node,allDraggedNodes:s.session.allNodes,event:o}),o.preventSigmaDefault()),n.emit("moveBody",{event:o,preventSigmaDefault:function(){return o.preventSigmaDefault()}})},e.handleLeave=function(i){var o=ht(i),s={event:o,preventSigmaDefault:function(){return o.preventSigmaDefault()}};n.hoverResolver.pointerLeft(),Ds(n,null,o),n.emit("leaveStage",s)},e.handleEnter=function(i){var o=ht(i);n.emit("enterStage",{event:o,preventSigmaDefault:function(){return o.preventSigmaDefault()}})};var r=function(o){return function(s){var l=ht(s),u={event:l,preventSigmaDefault:function(){return l.preventSigmaDefault()}},d=Cr(n,l,o);if(d){n.emit(bn(d.kind,o),yn(d,u));return}n.emit("".concat(o,"Stage"),u)}};e.handleClick=r("click"),e.handleRightClick=r("rightClick"),e.handleDoubleClick=r("doubleClick"),e.handleWheel=r("wheel"),e.handleDown=function(i){var o=ht(i),s={event:o,preventSigmaDefault:function(){return o.preventSigmaDefault()}},l=Cr(n,o,"down");if(l){l.kind==="node"&&n.settings.enableNodeDrag&&(n.dragManager.pendingNode=l.key),n.emit(bn(l.kind,"down"),yn(l,s));return}n.emit("downStage",s)},e.handleUp=function(i){var o=ht(i),s={event:o,preventSigmaDefault:function(){return o.preventSigmaDefault()}},l=n.dragManager.end();l&&n.emit("nodeDragEnd",U({node:l.node,allDraggedNodes:l.allNodes},s));var u=Cr(n,o,"up");if(u){n.emit(bn(u.kind,"up"),yn(u,s));return}n.emit("upStage",s)},a.on("mousemove",e.handleMove),a.on("mousemovebody",e.handleMoveBody),a.on("click",e.handleClick),a.on("rightClick",e.handleRightClick),a.on("doubleClick",e.handleDoubleClick),a.on("wheel",e.handleWheel),a.on("mousedown",e.handleDown),a.on("mouseup",e.handleUp),a.on("mouseleave",e.handleLeave),a.on("mouseenter",e.handleEnter),t.on("touchdown",e.handleDown),t.on("touchdown",e.handleMove),t.on("touchup",e.handleUp),t.on("touchmove",e.handleMove),t.on("tap",e.handleClick),t.on("doubletap",e.handleDoubleClick),t.on("touchmove",e.handleMoveBody)}function Gf(n,a){var t=n.graph,e=new Set(["x","y","zIndex","type"]);a.eachNodeAttributesUpdatedGraphUpdate=function(r){var i,o=(i=r.hints)===null||i===void 0?void 0:i.attributes,s=!o||o.some(function(l){return e.has(l)});n.refresh({partialGraph:{nodes:t.nodes()},skipIndexation:!s,schedule:!0})},a.eachEdgeAttributesUpdatedGraphUpdate=function(r){var i,o=(i=r.hints)===null||i===void 0?void 0:i.attributes,s=o&&["zIndex","type"].some(function(l){return o?.includes(l)});n.refresh({partialGraph:{edges:t.edges()},skipIndexation:!s,schedule:!0})},a.addNodeGraphUpdate=function(r){n.refresh({partialGraph:{nodes:[r.key]},skipIndexation:!1,schedule:!0})},a.updateNodeGraphUpdate=function(r){n.refresh({partialGraph:{nodes:[r.key]},skipIndexation:!1,schedule:!0})},a.dropNodeGraphUpdate=function(r){n.removeNode(r.key),n.scheduleProcess()},a.addEdgeGraphUpdate=function(r){var i=r.key;n.markNodesDirty([r.source,r.target]),n.edgeGroups.register(i);var o=n.edgeGroups.getSiblings(i);n.refresh({partialGraph:{edges:[i].concat(q(o))},schedule:!0})},a.updateEdgeGraphUpdate=function(r){n.refresh({partialGraph:{edges:[r.key]},skipIndexation:!1,schedule:!0})},a.dropEdgeGraphUpdate=function(r){var i=r.key;n.markNodesDirty([r.source,r.target]);var o=n.edgeGroups.getSiblings(i);n.edgeGroups.unregister(i),n.removeEdge(i);var s=z(o),l;try{for(s.s();!(l=s.n()).done;){var u=l.value;n.addEdge(u)}}catch(d){s.e(d)}finally{s.f()}n.scheduleProcess()},a.clearEdgesGraphUpdate=function(){n.clearEdgeState(),n.clearEdgeIndices(),n.refresh({schedule:!0})},a.clearGraphUpdate=function(){n.clearEdgeState(),n.clearNodeState(),n.clearEdgeIndices(),n.clearNodeIndices(),n.refresh({schedule:!0})},t.on("nodeAdded",a.addNodeGraphUpdate),t.on("nodeDropped",a.dropNodeGraphUpdate),t.on("nodeAttributesUpdated",a.updateNodeGraphUpdate),t.on("eachNodeAttributesUpdated",a.eachNodeAttributesUpdatedGraphUpdate),t.on("edgeAdded",a.addEdgeGraphUpdate),t.on("edgeDropped",a.dropEdgeGraphUpdate),t.on("edgeAttributesUpdated",a.updateEdgeGraphUpdate),t.on("eachEdgeAttributesUpdated",a.eachEdgeAttributesUpdatedGraphUpdate),t.on("edgesCleared",a.clearEdgesGraphUpdate),t.on("cleared",a.clearGraphUpdate)}function zf(n,a){n.removeListener("nodeAdded",a.addNodeGraphUpdate),n.removeListener("nodeDropped",a.dropNodeGraphUpdate),n.removeListener("nodeAttributesUpdated",a.updateNodeGraphUpdate),n.removeListener("eachNodeAttributesUpdated",a.eachNodeAttributesUpdatedGraphUpdate),n.removeListener("edgeAdded",a.addEdgeGraphUpdate),n.removeListener("edgeDropped",a.dropEdgeGraphUpdate),n.removeListener("edgeAttributesUpdated",a.updateEdgeGraphUpdate),n.removeListener("eachEdgeAttributesUpdated",a.eachEdgeAttributesUpdatedGraphUpdate),n.removeListener("edgesCleared",a.clearEdgesGraphUpdate),n.removeListener("cleared",a.clearGraphUpdate)}var Bf={x:.5,y:.5,angle:0,ratio:1},Uf=8,Of=.001;function Wf(n){var a=n.coords,t=n.nodeData,e=n.dimensions,r=n.stagePadding,i=n.zoomToSizeRatioFunction,o=n.itemSizesReference,s=n.fitLabels,l=n.nodeLabelBox,u=Object.keys(a);if(!u.length)return n.extent;for(var d=i(1)||1,c=o==="positions",h=e.width,f=e.height,g=n.extent,m=0;m<Uf;m++){for(var v=Zn(g),p={width:g.x[1]-g.x[0]||1,height:g.y[1]-g.y[0]||1},b=Qe(Bf,e,p,r),y=ms(b,v({x:0,y:0}),h,f),_=ms(b,v({x:1,y:0}),h,f),x=Math.hypot(_.x-y.x,_.y-y.y)||1,T=1/0,w=-1/0,S=1/0,D=-1/0,k=0,R=u.length;k<R;k++){var E=u[k],C=t[E],L=C.size/d*(c?x:1),I=-L,M=L,N=-L,F=L;if(s){var P=l(C,L);P&&(P.minX<I&&(I=P.minX),P.maxX>M&&(M=P.maxX),P.minY<N&&(N=P.minY),P.maxY>F&&(F=P.maxY))}var G=a[E],V=G.x,W=G.y;T=Math.min(T,V+I/x),w=Math.max(w,V+M/x),S=Math.min(S,W-F/x),D=Math.max(D,W-N/x)}var Z={x:[T,w],y:[S,D]},j=Math.max(Z.x[1]-Z.x[0],Z.y[1]-Z.y[0])||1,K=Math.max(Math.abs(Z.x[0]-g.x[0]),Math.abs(Z.x[1]-g.x[1]),Math.abs(Z.y[0]-g.y[0]),Math.abs(Z.y[1]-g.y[1]));if(g=Z,K/j<Of)break}return g}function ms(n,a,t,e){var r=Rt(n,a);return{x:(1+r.x)*t/2,y:(1-r.y)*e/2}}var Hf=typeof navigator<"u"&&/Mac|iP(hone|ad|od)/.test(navigator.platform),$f=1500,Vf=`.sigma-gesture-hint {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  text-align: center;
  padding: 1em;
  background: #00000066;
  color: #ffffff;
  font-size: 1em;
  pointer-events: none;
  transition: opacity 0.1s;
}`;function bs(n){var a,t,e=Nt("style");e.textContent=n,document.head.appendChild(e);var r=((a=(t=e.sheet)===null||t===void 0?void 0:t.cssRules.length)!==null&&a!==void 0?a:0)>0;return e.remove(),r}var ft=null;function jf(){return ft===null&&(ft=Vf,bs("@scope {}")&&(ft=`@scope {
`.concat(ft,`
}`)),bs("@layer sigma-gesture-hint {}")&&(ft=`@layer sigma-gesture-hint {
`.concat(ft,`
}`))),ft}var qf=(function(){function n(a){J(this,n),A(this,"hideTimeout",null),this.styleElement=Nt("style"),this.styleElement.textContent=jf(),a.appendChild(this.styleElement),this.element=Nt("div",{opacity:"0"},{class:"sigma-gesture-hint"}),a.appendChild(this.element)}return ee(n,[{key:"show",value:function(t,e){var r=this,i=t==="touch"?e.sharedGestureTouchMessage:Hf?e.sharedGestureAppleWheelMessage:e.sharedGestureWheelMessage;i&&(this.element.textContent=i,this.element.style.opacity="1",typeof this.hideTimeout=="number"&&clearTimeout(this.hideTimeout),this.hideTimeout=window.setTimeout(function(){r.hideTimeout=null,r.element.style.opacity="0"},$f))}},{key:"kill",value:function(){typeof this.hideTimeout=="number"&&clearTimeout(this.hideTimeout),this.styleElement.remove(),this.element.remove()}}])})(),Xf=(function(){function n(a){J(this,n),A(this,"readBuffer",null),A(this,"fence",null),A(this,"result",new Uint8Array(4)),A(this,"generation",0),A(this,"readGeneration",0),A(this,"lastEvent",null),A(this,"active",!1),A(this,"dirty",!1),A(this,"rafId",null),A(this,"killed",!1),this.options=a}return ee(n,[{key:"pointerMoved",value:function(t){this.lastEvent=t,this.active=!0,!this.options.isRenderPending()&&this.request()}},{key:"pointerLeft",value:function(){this.active=!1,this.dirty=!1}},{key:"frameRendered",value:function(){this.request()}},{key:"invalidate",value:function(){this.generation++}},{key:"request",value:function(){if(!(this.killed||!this.active||!this.lastEvent)){if(this.fence){this.dirty=!0;return}this.startRead()}}},{key:"startRead",value:function(){var t=this.options,e=t.gl,r=t.getFrameBuffer,i=t.getPixelRatio,o=t.getDownSizingRatio;this.readGeneration=this.generation;var s=this.lastEvent,l=Ua(e,s.x,s.y,i(),o()),u=re(l,2),d=u[0],c=u[1];this.readBuffer||(this.readBuffer=e.createBuffer()),e.bindFramebuffer(e.FRAMEBUFFER,r()),e.bindBuffer(e.PIXEL_PACK_BUFFER,this.readBuffer),e.bufferData(e.PIXEL_PACK_BUFFER,4,e.STREAM_READ),e.readPixels(d,c,1,1,e.RGBA,e.UNSIGNED_BYTE,0),e.bindBuffer(e.PIXEL_PACK_BUFFER,null),e.bindFramebuffer(e.FRAMEBUFFER,null),this.fence=e.fenceSync(e.SYNC_GPU_COMMANDS_COMPLETE,0),e.flush(),this.schedulePoll(s)}},{key:"schedulePoll",value:function(t){var e=this;this.rafId=requestAnimationFrame(function(){e.rafId=null,e.poll(t)})}},{key:"poll",value:function(t){var e=this.options,r=e.gl,i=e.onIndex;if(!(this.killed||!this.fence)){var o=r.clientWaitSync(this.fence,0,0);if(o===r.TIMEOUT_EXPIRED){this.schedulePoll(t);return}if(r.deleteSync(this.fence),this.fence=null,o!==r.WAIT_FAILED&&this.readGeneration===this.generation){r.bindBuffer(r.PIXEL_PACK_BUFFER,this.readBuffer),r.getBufferSubData(r.PIXEL_PACK_BUFFER,0,this.result),r.bindBuffer(r.PIXEL_PACK_BUFFER,null);var s=re(this.result,4),l=s[0],u=s[1],d=s[2],c=s[3];this.active&&i(Oa(l,u,d,c),t)}this.dirty&&(this.dirty=!1,this.active&&this.lastEvent&&!this.options.isRenderPending()&&this.startRead())}}},{key:"reset",value:function(){this.rafId!==null&&cancelAnimationFrame(this.rafId),this.rafId=null,this.fence=null,this.readBuffer=null,this.dirty=!1}},{key:"kill",value:function(){this.killed=!0,this.rafId!==null&&cancelAnimationFrame(this.rafId),this.rafId=null;var t=this.options.gl;this.fence&&t.deleteSync(this.fence),this.fence=null,this.readBuffer&&t.deleteBuffer(this.readBuffer),this.readBuffer=null}}])})(),ys=(function(){function n(a,t){J(this,n),this.key=a,this.size=t}return ee(n,null,[{key:"compare",value:function(t,e){return t.size>e.size?-1:t.size<e.size||t.key>e.key?1:-1}}])})(),pa=(function(){function n(){J(this,n),A(this,"width",0),A(this,"height",0),A(this,"cellSize",0),A(this,"columns",0),A(this,"rows",0),A(this,"cells",{})}return ee(n,[{key:"resizeAndClear",value:function(t,e){this.width=t.width,this.height=t.height,this.cellSize=e,this.columns=Math.ceil(t.width/e),this.rows=Math.ceil(t.height/e),this.cells={}}},{key:"getIndex",value:function(t){var e=Math.floor(t.x/this.cellSize),r=Math.floor(t.y/this.cellSize);return r*this.columns+e}},{key:"add",value:function(t,e,r){var i=new ys(t,e),o=this.getIndex(r),s=this.cells[o];s||(s=[],this.cells[o]=s),s.push(i)}},{key:"organize",value:function(){for(var t in this.cells){var e=this.cells[t];e.sort(ys.compare)}}},{key:"getLabelsToDisplay",value:function(t,e,r){var i=this.cellSize*this.cellSize,o=i/t/t,s=o*e/i,l=Math.ceil(s),u=[];if(r)for(var d=Math.max(0,Math.floor(r.x1/this.cellSize)),c=Math.min(this.columns-1,Math.floor(r.x2/this.cellSize)),h=Math.max(0,Math.floor(r.y1/this.cellSize)),f=Math.min(this.rows-1,Math.floor(r.y2/this.cellSize)),g=h;g<=f;g++)for(var m=d;m<=c;m++){var v=g*this.columns+m,p=this.cells[v];if(p)for(var b=0;b<Math.min(l,p.length);b++)u.push(p[b].key)}else for(var y in this.cells)for(var _=this.cells[y],x=0;x<Math.min(l,_.length);x++)u.push(_[x].key);return u}}])})();function Kf(n){var a=n.graph,t=n.hoveredNode,e=n.highlightedNodes,r=n.displayedNodeLabels,i=new Set,o=new Set(e);t&&o.add(t);var s=z(o),l;try{for(s.s();!(l=s.n()).done;){var u=l.value;a.hasNode(u)&&a.forEachEdge(u,function(f){i.add(f)})}}catch(f){s.e(f)}finally{s.f()}var d=z(r),c;try{var h=function(){var g=c.value;if(o.has(g))return 1;a.forEachEdge(g,function(m,v,p,b){var y=p===g?b:p;r.has(y)&&i.add(m)})};for(d.s();!(c=d.n()).done;)h()}catch(f){d.e(f)}finally{d.f()}return Array.from(i)}var Ht=150,$t=50,Yf={both:0,node:1,label:2},Zf={over:0,above:1,below:2,auto:3},xs=12,Qf=3,Jf=(function(){function n(a){J(this,n),A(this,"labelGrid",new pa),A(this,"edgeAnchorGrid",new pa),A(this,"displayedNodeLabels",new Set),A(this,"displayedEdgeLabels",new Set),A(this,"edgeLabelCandidates",[]),A(this,"renderedNodeLabels",new Set),A(this,"labelSizeCache",new Map),A(this,"framePassPoints",new Float32Array(0)),A(this,"labelsDirty",!0),this.internals=a}return ee(n,[{key:"resetFrame",value:function(){this.displayedNodeLabels=new Set,this.renderedNodeLabels=new Set,this.labelSizeCache.clear()}},{key:"clearEdgeLabels",value:function(){this.displayedEdgeLabels=new Set}},{key:"resetLabelGrid",value:function(){this.labelGrid=new pa,this.edgeAnchorGrid=new pa}},{key:"processWebGLLabels",value:function(t){for(var e,r=this.internals,i=r.labelProgram,o=r.primitives,s=r.nodeDataCache,l=(o==null||(e=o.nodes)===null||e===void 0||(e=e.label)===null||e===void 0||(e=e.font)===null||e===void 0?void 0:e.family)||"sans-serif",u=new Map,d=0,c=t.length;d<c;d++){var h=t[d],f=s[h];if(!(f.visibility==="hidden"||!f.label)){var g=f.labelFont||l,m=u.get(g);m?m.push(f.label):u.set(g,[f.label])}}var v=z(u),p;try{for(v.s();!(p=v.n()).done;){var b=re(p.value,2),y=b[0],_=b[1],x=ea(y),T=x.family,w=x.weight,S=x.style,D=i.registerFont(T,w,S);i.ensureGlyphsReady(_,D)}}catch(k){v.e(k)}finally{v.f()}}},{key:"measureNodeLabel",value:function(t){var e,r;if(!t.label)return{width:0,height:0,textHeight:0};var i=this.internals,o=i.labelProgram,s=i.primitives,l=(e=t.labelSize)!==null&&e!==void 0?e:14,u=t.labelFont||(s==null||(r=s.nodes)===null||r===void 0||(r=r.label)===null||r===void 0||(r=r.font)===null||r===void 0?void 0:r.family)||"sans-serif",d="".concat(t.label,"|").concat(l,"|").concat(u);if(this.labelSizeCache.has(d))return this.labelSizeCache.get(d);var c=ea(u),h=c.family,f=c.weight,g=c.style,m=o.registerFont(h,f,g),v=o.measureLabel(t.label,l,m);return this.labelSizeCache.set(d,v),v}},{key:"nodeLabelBox",value:function(t,e){var r,i,o,s,l;if(t.visibility==="hidden"||t.labelVisibility==="hidden")return null;var u=this.measureNodeLabel(t),d=u.width,c=u.height,h=u.textHeight;if(!d)return null;var f=(r=(i=this.internals.primitives)===null||i===void 0||(i=i.nodes)===null||i===void 0||(i=i.label)===null||i===void 0?void 0:i.margin)!==null&&r!==void 0?r:zt,g=e+f,m=t.labelBackgroundColor?(o=t.labelBackgroundPadding)!==null&&o!==void 0?o:yr:0,v=d/2,p=c/2,b=v+m,y=p+m,_=h/2,x=0,T=0;switch((s=t.labelPosition)!==null&&s!==void 0?s:"right"){case"left":x=-(g+v);break;case"above":T=-(g+_);break;case"below":T=g+_;break;case"over":break;default:x=g+v}var w=(l=t.labelAngle)!==null&&l!==void 0?l:0,S=Ba({x,y:T},w),D=S.x,k=S.y,R=Math.abs(Math.cos(w)),E=Math.abs(Math.sin(w)),C=R*b+E*y,L=E*b+R*y;return{minX:D-C,maxX:D+C,minY:k-L,maxY:k+L}}},{key:"computeDisplayedNodeLabels",value:function(){var t=this.internals.getCameraState(),e=this.internals.getDimensions(),r=e.width,i=e.height,o=this.internals.viewportToFramedGraph({x:-Ht,y:-$t}),s=this.internals.viewportToFramedGraph({x:r+Ht,y:-$t}),l=this.internals.viewportToFramedGraph({x:-Ht,y:i+$t}),u=this.internals.viewportToFramedGraph({x:r+Ht,y:i+$t}),d=Math.min(o.x,s.x,l.x,u.x),c=Math.max(o.x,s.x,l.x,u.x),h=Math.min(o.y,s.y,l.y,u.y),f=Math.max(o.y,s.y,l.y,u.y),g=Qe({x:.5,y:.5,ratio:1,angle:0},{width:r,height:i},this.internals.getGraphDimensions(),this.internals.getStagePadding()),m=function(P){var G=Rt(g,P);return{x:(1+G.x)*r/2,y:(1-G.y)*i/2}},v=m({x:d,y:h}),p=m({x:c,y:h}),b=m({x:d,y:f}),y=m({x:c,y:f}),_={x1:Math.min(v.x,p.x,b.x,y.x),y1:Math.min(v.y,p.y,b.y,y.y),x2:Math.max(v.x,p.x,b.x,y.x),y2:Math.max(v.y,p.y,b.y,y.y)},x=this.internals,T=x.settings,w=x.nodeDataCache,S=x.nodesWithForcedLabels,D=this.labelGrid.getLabelsToDisplay(t.ratio,T.labelDensity,_);lr(D,S);for(var k=0,R=D.length;k<R;k++){var E=D[k],C=w[E];if(!this.displayedNodeLabels.has(E)&&!(C.visibility==="hidden"||C.labelVisibility==="hidden")&&C.label&&!(C.x<d||C.x>c||C.y<h||C.y>f)){var L=this.internals.framedGraphToViewport(C),I=L.x,M=L.y,N=this.internals.scaleSize(C.size);!et(C)&&N<T.labelRenderedSizeThreshold||I<-Ht-N||I>r+Ht+N||M<-$t-N||M>i+$t+N||this.displayedNodeLabels.add(E)}}}},{key:"buildFramePassPoints",value:function(){var t=this.internals,e=t.nodeDataCache,r=t.nodeDataTexture;if(!r)return{data:this.framePassPoints,count:0};var i=this.displayedNodeLabels.size*3;this.framePassPoints.length<i&&(this.framePassPoints=new Float32Array(i));var o=this.framePassPoints,s=0,l=z(this.displayedNodeLabels),u;try{for(l.s();!(u=l.n()).done;){var d,c,h=u.value,f=e[h];if(f){var g=r.getIndex(h);g<0||(o[s*3]=g,o[s*3+1]=(d=Gt[f.labelPosition||We.labelPosition])!==null&&d!==void 0?d:0,o[s*3+2]=(c=f.labelAngle)!==null&&c!==void 0?c:0,s++)}}}catch(m){l.e(m)}finally{l.f()}return{data:o,count:s}}},{key:"renderWebGLLabels",value:function(t,e){var r=this.internals,i=r.nodeDataCache,o=r.labelProgram,s=r.primitives,l=r.nodeDataTexture,u=[],d=z(this.displayedNodeLabels),c;try{for(d.s();!(c=d.n()).done;){var h=c.value;if(!this.renderedNodeLabels.has(h)){var f=i[h];e&&f.labelDepth!==e||(this.renderedNodeLabels.add(h),u.push(h))}}}catch(fe){d.e(fe)}finally{d.f()}if(u.length!==0){if(this.labelsDirty){for(var g,m,v,p=0,b=0,y=u.length;b<y;b++){var _=i[u[b]];p+=_.label.length}o.reallocate(p);for(var x=14,T=(g=s==null||(m=s.nodes)===null||m===void 0||(m=m.label)===null||m===void 0?void 0:m.margin)!==null&&g!==void 0?g:zt,w=We.labelPosition,S=(s==null||(v=s.nodes)===null||v===void 0||(v=v.label)===null||v===void 0||(v=v.font)===null||v===void 0?void 0:v.family)||"sans-serif",D=new Map,k=0,R=0,E=u.length;R<E;R++){var C,L,I,M,N=u[R],F=i[N],P=F.labelFont||S,G=D.get(P);if(G===void 0){var V=ea(P),W=V.family,Z=V.weight,j=V.style;G=o.registerFont(W,Z,j),D.set(P,G)}var K={text:F.label,x:F.x,y:F.y,size:(C=F.labelSize)!==null&&C!==void 0?C:x,color:F.labelColor,nodeSize:F.size,margin:T,position:(L=F.labelPosition)!==null&&L!==void 0?L:w,hidden:!1,forceLabel:et(F),type:"default",zIndex:(I=F.zIndex)!==null&&I!==void 0?I:0,parentType:"node",parentKey:N,fontKey:G,labelAngle:(M=F.labelAngle)!==null&&M!==void 0?M:0,nodeIndex:l.getIndex(N)},me=o.processLabel(N,k,K);k+=me}o.invalidateBuffers()}o.render(t)}}},{key:"renderBackdrops",value:function(t,e){var r=this.internals,i=r.backdropProgram,o=r.nodeDataCache,s=r.nodesWithBackdrop,l=r.attachmentManager,u=r.pixelRatio,d=r.nodeDataTexture,c=[],h=z(s),f;try{for(h.s();!(f=h.n()).done;){var g,m=f.value,v=o[m];if(!(!v||v.visibility==="hidden")&&!(e&&v.depth!==e)){var p=(g=d?.getIndex(m))!==null&&g!==void 0?g:-1;p<0||c.push({key:m,nodeIndex:p})}}}catch(Ie){h.e(Ie)}finally{h.f()}if(c.length!==0){i.reallocate(c.length);for(var b=0;b<c.length;b++){var y,_,x,T,w,S,D,k,R=c[b],E=R.key,C=R.nodeIndex,L=o[E],I=this.displayedNodeLabels.has(E),M=I?this.measureNodeLabel(L):{width:0,height:0,textHeight:0},N=M.textHeight,F=M.width,P=M.height,G=0,V=0;if(I&&L.labelAttachment&&l){var W=l.getEntry(E,L.labelAttachment);if(W){var Z=L.labelAttachmentPlacement||"below";if(Z==="below"||Z==="above"){var j=W.height/u;P+=j+at,F=Math.max(F,W.width/u),V=Z==="below"?(j+at)/2:-(j+at)/2}else{var K=W.width/u;F+=K+at,P=Math.max(P,W.height/u),G=Z==="right"?(K+at)/2:-(K+at)/2}}}var me=L.backdropColor?Je(L.backdropColor):[255,255,255,255],fe=L.backdropShadowColor?Je(L.backdropShadowColor):[0,0,0,128],Se=me.map(function(Ie){return Ie/255}),ze=fe.map(function(Ie){return Ie/255}),je=(y=L.backdropShadowBlur)!==null&&y!==void 0?y:12,Fe=(_=L.backdropPadding)!==null&&_!==void 0?_:6,qe=L.backdropBorderColor?Je(L.backdropBorderColor):[0,0,0,0],Tn=qe.map(function(Ie){return Ie/255}),Xe=(x=L.backdropBorderWidth)!==null&&x!==void 0?x:0,Xt=(T=L.backdropCornerRadius)!==null&&T!==void 0?T:0,Kt=(w=L.backdropLabelPadding)!==null&&w!==void 0?w:-1,Aa=Kt<0?Fe:Kt,Sn=(S=Yf[(D=L.backdropArea)!==null&&D!==void 0?D:"both"])!==null&&S!==void 0?S:0,Yt={key:E,nodeIndex:C,label:L.label,labelWidth:F,labelHeight:P,textHeight:N,type:"default",position:L.labelPosition||We.labelPosition,labelAngle:(k=L.labelAngle)!==null&&k!==void 0?k:0,backdropColor:Se,backdropShadowColor:ze,backdropShadowBlur:je,backdropPadding:Fe,backdropBorderColor:Tn,backdropBorderWidth:Xe,backdropCornerRadius:Xt,backdropLabelPadding:Aa,backdropArea:Sn,labelBoxOffset:[G,V]};i.processBackdrop(b,Yt)}i.invalidateBuffers(),i.render(t)}}},{key:"renderLabelBackgrounds",value:function(t,e){var r=this.internals,i=r.labelBackgroundProgram,o=r.nodeDataCache,s=r.nodeDataTexture,l=ye.nodeLabel.writesPickingThisFrame(this.internals),u=[],d=z(this.displayedNodeLabels),c;try{for(d.s();!(c=d.n()).done;){var h=c.value,f=o[h];!f||f.visibility==="hidden"||e&&f.labelDepth!==e||!l&&!f.labelBackgroundColor||u.push(h)}}catch(C){d.e(C)}finally{d.f()}if(u.length!==0){i.reallocate(u.length);for(var g=0;g<u.length;g++){var m,v,p,b,y=u[g],_=o[y],x=(m=s?.getIndex(y))!==null&&m!==void 0?m:-1;if(!(x<0)){var T=this.measureNodeLabel(_),w=T.width,S=T.height,D=T.textHeight,k=gt(this.internals.pickingState,"nodeLabel",y)||gt(this.internals.pickingState,"node",y),R=_.labelBackgroundColor?De(_.labelBackgroundColor):De("transparent"),E={nodeIndex:x,id:Dt(k),color:R,labelWidth:w,labelHeight:S,textHeight:D,positionMode:(v=Gt[_.labelPosition||We.labelPosition])!==null&&v!==void 0?v:0,labelAngle:(p=_.labelAngle)!==null&&p!==void 0?p:0,padding:(b=_.labelBackgroundPadding)!==null&&b!==void 0?b:yr};i.processLabelBackground(g,E)}}i.invalidateBuffers(),i.render(t)}}},{key:"cacheAttachments",value:function(t){var e=this.internals,r=e.attachmentManager,i=e.pixelRatio,o=e.nodeDataCache,s=e.nodesWithBackdrop,l=e.graph;if(r){var u=z(s),d;try{for(u.s();!(d=u.n()).done;){var c=d.value;if(this.displayedNodeLabels.has(c)){var h=o[c];if(!(!h||h.visibility==="hidden")&&!(t&&h.depth!==t)&&h.labelAttachment){var f=l.getNodeAttributes(c),g=this.measureNodeLabel(h),m=g.width,v=g.height,p={node:c,attributes:f,pixelRatio:i,labelWidth:m,labelHeight:v};r.renderAttachment(c,h.labelAttachment,p)}}}}catch(b){u.e(b)}finally{u.f()}r.regenerateAtlas()}}},{key:"renderAttachments",value:function(t,e){var r=this.internals,i=r.attachmentManager,o=r.attachmentProgram,s=r.nodeDataCache,l=r.nodesWithBackdrop,u=r.pixelRatio,d=r.nodeDataTexture;if(!(!i||!o)){var c=0;o.reallocateAttachments(l.size);var h=z(l),f;try{for(h.s();!(f=h.n()).done;){var g,m,v,p,b=f.value;if(this.displayedNodeLabels.has(b)){var y=s[b];if(!(!y||y.visibility==="hidden")&&!(e&&y.labelDepth!==e)&&y.labelAttachment){var _=i.getEntry(b,y.labelAttachment);if(_){var x=(g=d?.getIndex(b))!==null&&g!==void 0?g:-1;if(!(x<0)){var T=this.measureNodeLabel(y),w=T.width,S=T.height,D=T.textHeight,k=(m=Go[y.labelAttachmentPlacement||"below"])!==null&&m!==void 0?m:0;o.processAttachment(c,{nodeIndex:x,atlasX:_.x,atlasY:_.y,atlasW:_.width,atlasH:_.height,attachWidth:_.width/u,attachHeight:_.height/u,positionMode:(v=Gt[y.labelPosition||We.labelPosition])!==null&&v!==void 0?v:0,attachmentPlacement:k,labelWidth:w,labelHeight:S,textHeight:D,labelAngle:(p=y.labelAngle)!==null&&p!==void 0?p:0}),c++}}}}}}catch(R){h.e(R)}finally{h.f()}c!==0&&(o.reallocateAttachments(c),i.bindTexture(gn),o.invalidateBuffers(),o.render(t))}}},{key:"computeDisplayedEdgeLabels",value:function(){var t=this.internals,e=t.graph,r=t.stateManager,i=t.settings,o=t.edgesWithForcedLabels,s=r.getHighlightedNodes(),l=i.edgeLabelAnchors==="allNodes"?new Set(this.edgeAnchorGrid.getLabelsToDisplay(this.internals.getCameraState().ratio,i.labelDensity)):this.displayedNodeLabels,u=r.hovered,d=Kf({graph:e,hoveredNode:u?.kind==="node"?u.key:null,displayedNodeLabels:l,highlightedNodes:s});lr(d,o),this.edgeLabelCandidates=d,this.displayedEdgeLabels=new Set}},{key:"filterEdgeLabelsForDepth",value:function(t){for(var e=this.internals,r=e.graph,i=e.nodeDataCache,o=e.edgeDataCache,s=[],l=new Set,u=0,d=this.edgeLabelCandidates.length;u<d;u++){var c=this.edgeLabelCandidates[u];if(!l.has(c)){l.add(c);var h=r.extremities(c),f=i[h[0]],g=i[h[1]],m=o[c];!m||!f||!g||m.visibility==="hidden"||m.labelVisibility==="hidden"||f.visibility==="hidden"||g.visibility==="hidden"||t&&m.labelDepth!==t||m.label&&s.push(c)}}return s}},{key:"renderEdgeLabels",value:function(t,e){var r=this.internals,i=r.graph,o=r.nodeDataCache,s=r.edgeDataCache,l=r.primitives,u=r.edgeLabelProgram,d=r.nodeDataTexture,c=r.edgeDataTexture;if(u){var h=this.filterEdgeLabelsForDepth(e),f=z(h),g;try{for(f.s();!(g=f.n()).done;){var m=g.value;this.displayedEdgeLabels.add(m)}}catch(K){f.e(K)}finally{f.f()}if(h.length!==0){if(this.labelsDirty){var v,p,b=0,y=z(h),_;try{for(y.s();!(_=y.n()).done;){var x=_.value;b+=s[x].label.length}}catch(K){y.e(K)}finally{y.f()}u.reallocate(b);var T=(v=l==null||(p=l.edges)===null||p===void 0||(p=p.label)===null||p===void 0?void 0:p.margin)!==null&&v!==void 0?v:5,w="over",S=0,D=z(h),k;try{for(D.s();!(k=D.n()).done;){var R,E,C=k.value,L=i.extremities(C),I=L[0],M=L[1],N=o[I],F=o[M],P=s[C],G=d.getIndex(I),V=d.getIndex(M),W=c.getIndex(C),Z={text:P.label,x:(N.x+F.x)/2,y:(N.y+F.y)/2,size:xs,color:P.labelColor,nodeSize:0,nodeIndex:-1,margin:T,position:(R=P.labelPosition)!==null&&R!==void 0?R:w,hidden:!1,forceLabel:et(P),type:"default",zIndex:(E=P.zIndex)!==null&&E!==void 0?E:0,parentType:"edge",parentKey:C,fontKey:"",labelAngle:0,sourceX:N.x,sourceY:N.y,targetX:F.x,targetY:F.y,sourceSize:N.size,targetSize:F.size,sourceShape:N.shape||"circle",targetShape:F.shape||"circle",edgeSize:P.size,offset:0,edgeAttributes:P,sourceNodeIndex:G,targetNodeIndex:V,edgeIndex:W},j=u.processEdgeLabel(C,S,Z);S+=j}}catch(K){D.e(K)}finally{D.f()}u.invalidateBuffers()}u.render(t)}}}},{key:"renderEdgeLabelBackgrounds",value:function(t,e){var r,i,o=this.internals,s=o.edgeLabelBackgroundProgram,l=o.edgeLabelProgram,u=o.edgeDataCache,d=o.primitives,c=o.edgeDataTexture;if(!(!c||!l||!s)){var h=ye.edgeLabel.writesPickingThisFrame(this.internals),f=(r=d==null||(i=d.edges)===null||i===void 0||(i=i.label)===null||i===void 0?void 0:i.margin)!==null&&r!==void 0?r:5,g="over",m=this.filterEdgeLabelsForDepth(e),v=[],p=z(m),b;try{for(p.s();!(b=p.n()).done;){var y=b.value;!h&&!u[y].labelBackgroundColor||v.push(y)}}catch(N){p.e(N)}finally{p.f()}if(v.length!==0){s.reallocate(v.length);for(var _=0;_<v.length;_++){var x,T,w,S=v[_],D=u[S],k=D.label,R=l.measureLabelAtlasWidth(k),E=(x=D.labelPosition)!==null&&x!==void 0?x:g,C=typeof E=="string"&&(T=Zf[E])!==null&&T!==void 0?T:0,L=gt(this.internals.pickingState,"edgeLabel",S)||gt(this.internals.pickingState,"edge",S),I=D.labelBackgroundColor?De(D.labelBackgroundColor):De("transparent"),M={edgeIndex:c.getIndex(S),baseFontSize:xs,totalTextWidth:R,positionMode:C,margin:f,padding:(w=D.labelBackgroundPadding)!==null&&w!==void 0?w:Qf,color:I,id:Dt(L),edgeAttributes:D};s.processEdgeLabelBackground(_,S,M)}s.invalidateBuffers(),s.render(t)}}}}])})(),eg=(function(){function n(a,t,e,r){J(this,n),A(this,"nodeStates",new Map),A(this,"edgeStates",new Map),A(this,"hovered",null),A(this,"dirtyNodes",new Set),A(this,"dirtyEdges",new Set),A(this,"graphStateChanged",!1),A(this,"graphStateFlagsDirty",!1),this.scheduleRefresh=a,this.customNodeStateDefaults=t,this.customEdgeStateDefaults=e,this.customGraphStateDefaults=r,this.graphState=Ka(r)}return ee(n,[{key:"getNodeState",value:function(t){t=""+t;var e=this.nodeStates.get(t);return e||(e=Zi(this.customNodeStateDefaults),this.nodeStates.set(t,e)),e}},{key:"getEdgeState",value:function(t){t=""+t;var e=this.edgeStates.get(t);return e||(e=Qi(this.customEdgeStateDefaults),this.edgeStates.set(t,e)),e}},{key:"getGraphState",value:function(){return this.flushGraphStateFlags(),this.graphState}},{key:"getHighlightedNodes",value:function(){var t=new Set,e=z(this.nodeStates),r;try{for(e.s();!(r=e.n()).done;){var i=re(r.value,2),o=i[0],s=i[1];s.isHighlighted&&t.add(o)}}catch(l){e.e(l)}finally{e.f()}return t}},{key:"setNodeState",value:function(t,e){t=""+t;var r=this.getNodeState(t);if(It(r,e)){var i=U(U({},r),e);this.nodeStates.set(t,i),this.dirtyNodes.add(t),this.updateHoveredNodeTracking(t,r,i),this.graphStateFlagsDirty=!0,this.scheduleRefresh()}}},{key:"setEdgeState",value:function(t,e){t=""+t;var r=this.getEdgeState(t);if(It(r,e)){var i=U(U({},r),e);this.edgeStates.set(t,i),this.dirtyEdges.add(t),this.updateHoveredEdgeTracking(t,r,i),this.graphStateFlagsDirty=!0,this.scheduleRefresh()}}},{key:"setGraphState",value:function(t){if(It(this.graphState,t)){var e=U(U({},this.graphState),t);e.isIdle=!e.isPanning&&!e.isZooming&&!e.isDragging,this.graphState=e,this.graphStateChanged=!0,this.scheduleRefresh()}}},{key:"setNodesState",value:function(t,e){var r=!1,i=z(t),o;try{for(i.s();!(o=i.n()).done;){var s=o.value;s=""+s;var l=this.getNodeState(s);if(It(l,e)){var u=U(U({},l),e);this.nodeStates.set(s,u),this.dirtyNodes.add(s),this.updateHoveredNodeTracking(s,l,u),r=!0}}}catch(d){i.e(d)}finally{i.f()}r&&(this.graphStateFlagsDirty=!0,this.scheduleRefresh())}},{key:"setEdgesState",value:function(t,e){var r=!1,i=z(t),o;try{for(i.s();!(o=i.n()).done;){var s=o.value;s=""+s;var l=this.getEdgeState(s);if(It(l,e)){var u=U(U({},l),e);this.edgeStates.set(s,u),this.dirtyEdges.add(s),this.updateHoveredEdgeTracking(s,l,u),r=!0}}}catch(d){i.e(d)}finally{i.f()}r&&(this.graphStateFlagsDirty=!0,this.scheduleRefresh())}},{key:"markNodesDirty",value:function(t){var e=z(t),r;try{for(e.s();!(r=e.n()).done;){var i=r.value;this.dirtyNodes.add(i)}}catch(o){e.e(o)}finally{e.f()}this.scheduleRefresh()}},{key:"removeNode",value:function(t){this.nodeStates.delete(t),this.dirtyNodes.delete(t),this.clearHoveredFor("node",t),this.graphStateFlagsDirty=!0,this.scheduleRefresh()}},{key:"removeEdge",value:function(t){this.edgeStates.delete(t),this.dirtyEdges.delete(t),this.clearHoveredFor("edge",t),this.graphStateFlagsDirty=!0,this.scheduleRefresh()}},{key:"pruneNodes",value:function(t){var e=z(this.nodeStates.keys()),r;try{for(e.s();!(r=e.n()).done;){var i=r.value;t(i)||this.removeNode(i)}}catch(o){e.e(o)}finally{e.f()}}},{key:"pruneEdges",value:function(t){var e=z(this.edgeStates.keys()),r;try{for(e.s();!(r=e.n()).done;){var i=r.value;t(i)||this.removeEdge(i)}}catch(o){e.e(o)}finally{e.f()}}},{key:"clearNodes",value:function(){this.nodeStates.clear(),this.dirtyNodes.clear(),this.clearHoveredForKinds(ma("node")),this.graphStateFlagsDirty=!0,this.scheduleRefresh()}},{key:"clearEdges",value:function(){this.edgeStates.clear(),this.dirtyEdges.clear(),this.clearHoveredForKinds(ma("edge")),this.graphStateFlagsDirty=!0,this.scheduleRefresh()}},{key:"resetGraphState",value:function(){this.graphState=Ka(this.customGraphStateDefaults),this.graphStateChanged=!1,this.graphStateFlagsDirty=!1}},{key:"clearDirtyTracking",value:function(){this.dirtyNodes.clear(),this.dirtyEdges.clear(),this.graphStateChanged=!1}},{key:"setHovered",value:function(t){this.hovered=t}},{key:"clearHoveredFor",value:function(t,e){this.hovered&&this.hovered.key===e&&ma(t).includes(this.hovered.kind)&&(this.hovered=null)}},{key:"clearHoveredForKinds",value:function(t){this.hovered&&t.includes(this.hovered.kind)&&(this.hovered=null)}},{key:"updateGraphStateFromNodes",value:function(){var t,e=!1,r=!1,i=!1,o=z(this.nodeStates),s;try{for(o.s();!(s=o.n()).done;){var l=re(s.value,2),u=l[1];if(u.isHovered&&(e=!0),u.isHighlighted&&(r=!0),u.isDragged&&(i=!0),e&&r&&i)break}}catch(c){o.e(c)}finally{o.f()}!e&&((t=this.hovered)===null||t===void 0?void 0:t.kind)==="edge"&&(e=!0);var d=!this.graphState.isPanning&&!this.graphState.isZooming&&!i;(this.graphState.hasHovered!==e||this.graphState.hasHighlighted!==r||this.graphState.isDragging!==i||this.graphState.isIdle!==d)&&(this.graphStateChanged=!0),this.graphState=U(U({},this.graphState),{},{hasHovered:e,hasHighlighted:r,isDragging:i,isIdle:d})}},{key:"updateGraphStateFromEdges",value:function(){var t,e=((t=this.hovered)===null||t===void 0?void 0:t.kind)==="node";if(!e){var r=z(this.edgeStates),i;try{for(r.s();!(i=r.n()).done;){var o=re(i.value,2),s=o[1];if(s.isHovered){e=!0;break}}}catch(l){r.e(l)}finally{r.f()}}this.graphState.hasHovered!==e&&(this.graphStateChanged=!0),this.graphState=U(U({},this.graphState),{},{hasHovered:e})}},{key:"flushGraphStateFlags",value:function(){this.graphStateFlagsDirty&&(this.updateGraphStateFromNodes(),this.updateGraphStateFromEdges(),this.graphStateFlagsDirty=!1)}},{key:"updateHoveredNodeTracking",value:function(t,e,r){var i;if(e.isHovered!==r.isHovered)if(r.isHovered){var o;if(((o=this.hovered)===null||o===void 0?void 0:o.kind)==="node"&&this.hovered.key!==t){var s=this.hovered.key,l=this.getNodeState(s);this.nodeStates.set(s,U(U({},l),{},{isHovered:!1})),this.dirtyNodes.add(s)}this.hovered={kind:"node",key:t}}else((i=this.hovered)===null||i===void 0?void 0:i.kind)==="node"&&this.hovered.key===t&&(this.hovered=null)}},{key:"updateHoveredEdgeTracking",value:function(t,e,r){var i;if(e.isHovered!==r.isHovered)if(r.isHovered){var o;if(((o=this.hovered)===null||o===void 0?void 0:o.kind)==="edge"&&this.hovered.key!==t){var s=this.hovered.key,l=this.getEdgeState(s);this.edgeStates.set(s,U(U({},l),{},{isHovered:!1})),this.dirtyEdges.add(s)}this.hovered={kind:"edge",key:t}}else((i=this.hovered)===null||i===void 0?void 0:i.kind)==="edge"&&this.hovered.key===t&&(this.hovered=null)}}])})(),_s=1,Ts=2,Ss=3,Es=4,tg=(function(n){function a(t,e){var r,i,o,s,l,u=arguments.length>2&&arguments[2]!==void 0?arguments[2]:{};J(this,a),l=le(this,a),A(l,"nodeReducer",null),A(l,"edgeReducer",null),A(l,"stageCanvas",null),A(l,"mouseLayer",null),A(l,"gestureHint",null),A(l,"extraElements",{}),A(l,"webGLContext",null),A(l,"pickingFrameBuffer",null),A(l,"pickingTexture",null),A(l,"pickingDepthBuffer",null),A(l,"activeListeners",{}),A(l,"nodeVariableEntries",[]),A(l,"edgeVariableEntries",[]),A(l,"edgePathsByName",new Map),A(l,"nodeProgramIndex",{}),A(l,"edgeProgramIndex",{}),A(l,"edgeTextureIndexCache",{}),A(l,"nodeGraphCoords",{}),A(l,"nodeExtent",{x:[0,1],y:[0,1]}),A(l,"matrix",Re()),A(l,"invMatrix",Re()),A(l,"correctionRatio",1),A(l,"frameId",0),A(l,"customBBox",null),A(l,"gpuTimerExt",void 0),A(l,"activeGpuTimerQuery",null),A(l,"pendingGpuTimerQueries",[]),A(l,"normalizationFunction",Zn({x:[0,1],y:[0,1]})),A(l,"graphToViewportRatio",1),A(l,"pickingState",Lf()),A(l,"prevNodeVisibilities",{}),A(l,"width",0),A(l,"height",0),A(l,"autoRescaleFrozen",!1),A(l,"stylesDeclaration",null),A(l,"resolvedStageStyle",{}),A(l,"renderFrame",null),A(l,"contextLost",!1),A(l,"pendingProcess","full"),A(l,"needToRefreshState",!1),A(l,"checkEdgesEventsFrame",null),A(l,"edgeStyleAnalysis",{dependency:"static",xAttribute:null,yAttribute:null}),A(l,"depthLayers",q(Wn)),A(l,"customLayerPrograms",new Map),A(l,"nodeShapeSlug",null),A(l,"sdfAtlas",null),A(l,"depthRanges",{nodes:{},edges:{}}),A(l,"nodeBaseDepth",{}),A(l,"edgeBaseDepth",{});var d=u.primitives,c=u.styles,h=u.settings,f=h===void 0?{}:h,g=u.nodeReducer,m=u.edgeReducer,v=u.customNodeState,p=u.customEdgeState,b=u.customGraphState;l.stateManager=new eg(function(){return l.scheduleStateRefresh()},v,p,b);var y=d??er;l.stylesDeclaration=c?{nodes:(r=c.nodes)!==null&&r!==void 0?r:$n.nodes,edges:(i=c.edges)!==null&&i!==void 0?i:$n.edges,stage:c.stage}:$n,l.nodeReducer=g??null,l.edgeReducer=m??null;var _=Vn(l.stylesDeclaration.nodes);l.nodeReducer&&(_.dependency="graph-state"),l.edgeStyleAnalysis=Vn(l.stylesDeclaration.edges),l.edgeReducer&&(l.edgeStyleAnalysis.dependency="graph-state"),l.stylesDeclaration.stage&&(l.resolvedStageStyle=Ja(l.stylesDeclaration.stage,l.stateManager.graphState));var x=bo(f);if(Jn(x),x.enableNodeDrag){var T=_.xAttribute,w=_.yAttribute;if((!T||!w)&&!x.dragPositionToAttributes)throw new Error('Sigma: `enableNodeDrag` is true but position attribute names could not be inferred from styles. Either use attribute bindings for x/y in your node styles (e.g. `x: { attribute: "x" }`), or provide a `dragPositionToAttributes` setting.')}if(mo(t),!(e instanceof HTMLElement))throw new Error("Sigma: container should be an html element.");l.container=e,l.edgeGroups=new Df(t,function(F,P){for(var G=0;G<F.length;G++){var V=l.stateManager.getEdgeState(F[G]);V.parallelIndex=G,V.parallelCount=P}});var S=new Rf(t,l.viewportToGraph.bind(l),l.setNodesState.bind(l),function(F,P){return l.emit(F,P)});if(l.depthLayers=(o=y.depthLayers)!==null&&o!==void 0?o:q(Wn),!(c!=null&&c.nodes)&&!Un.every(function(F){return l.depthLayers.includes(F)}))throw new Error("Sigma: depthLayers must include ".concat(Un.join(", ")," for the built-in node styles."));if(!(c!=null&&c.edges)&&!On.every(function(F){return l.depthLayers.includes(F)}))throw new Error("Sigma: depthLayers must include ".concat(On.join(", ")," for the built-in edge styles."));l.itemBuckets={nodes:new Dr(l.depthLayers),edges:new Dr(l.depthLayers)},l.initWebGLContext(),l.mouseLayer=Nt("div",{position:"absolute",touchAction:"none",userSelect:"none"},{class:"sigma-mouse"}),l.container.appendChild(l.mouseLayer),l.resolvedStageStyle.background&&(l.container.style.backgroundColor=l.resolvedStageStyle.background),l.resolvedStageStyle.cursor&&(l.container.style.cursor=l.resolvedStageStyle.cursor);var D=new is(l.webGLContext),k=new Lr(l.webGLContext,{channels:1}),R=new os(l.webGLContext),E=new Lr(l.webGLContext,{channels:4}),C=l.webGLContext,L=new Xf({gl:C,getFrameBuffer:function(){return l.pickingFrameBuffer},getPixelRatio:function(){return l.internals.pixelRatio},getDownSizingRatio:function(){return l.internals.settings.pickingDownSizingRatio},isRenderPending:function(){return l.renderFrame!==null},onIndex:function(P,G){var V;return Ds(l.internals,(V=l.pickingState.lookup[P])!==null&&V!==void 0?V:null,G)}}),I=l.initPrograms(y,x),M=y==null||(s=y.nodes)===null||s===void 0?void 0:s.labelAttachments,N=null;return M&&Object.keys(M).length>0&&(N=new rs(C,M,function(){return l.scheduleRender()})),l.internals=U(U({nodeDataCache:{},edgeDataCache:{},nodesWithForcedLabels:new Set,nodesWithBackdrop:new Set,edgesWithForcedLabels:new Set,settings:x,primitives:y,pixelRatio:sn(),graph:t,stateManager:l.stateManager,dragManager:S,hoverResolver:L,nodeStyleAnalysis:_,pickingState:l.pickingState},I),{},{attachmentManager:N,nodeDataTexture:D,nodeFrameTexture:k,edgeDataTexture:R,edgeFrameTexture:E,getDimensions:function(){return l.getDimensions()},getGraphDimensions:function(){return l.getGraphDimensions()},getStagePadding:function(){return l.getStagePadding()},getCameraState:function(){return l.camera.getState()},getHitAtPosition:function(P){return l.getHitAtPosition(P)},setNodeState:function(P,G){return l.setNodeState(P,G)},setEdgeState:function(P,G){return l.setEdgeState(P,G)},updateContainerCursor:function(){return l.updateContainerCursor()},scheduleRefresh:function(){return l.scheduleRefresh()},viewportToFramedGraph:function(P){return l.viewportToFramedGraph(P)},viewportToGraph:function(P){return l.viewportToGraph(P)},framedGraphToViewport:function(P){return l.framedGraphToViewport(P)},scaleSize:function(P){return l.scaleSize(P)},emit:function(P,G){return l.emit(P,G)}}),l.labelRenderer=new Jf(l.internals),l.resize(),l.initializeWebGLLabels(),l.camera=new us,l.bindCameraHandlers(),l.mouseCaptor=new Sf(l.mouseLayer,l),l.mouseCaptor.setSettings(l.internals.settings),l.touchCaptor=new wf(l.mouseLayer,l),l.touchCaptor.setSettings(l.internals.settings),l.bindEventHandlers(),l.bindGraphHandlers(),l.handleSettingsUpdate(),l.refresh(),l}return ue(a,n),ee(a,[{key:"initializeWebGLLabels",value:function(){this.sdfAtlas=new ut,this.sdfAtlas.registerFont({family:"sans-serif",weight:"normal",style:"normal"})}},{key:"resetWebGLTexture",value:function(){var e=this.webGLContext;if(!this.pickingFrameBuffer)return this;var r=Math.ceil(this.width*this.internals.pixelRatio/this.internals.settings.pickingDownSizingRatio),i=Math.ceil(this.height*this.internals.pixelRatio/this.internals.settings.pickingDownSizingRatio);e.bindFramebuffer(e.FRAMEBUFFER,this.pickingFrameBuffer),this.pickingTexture&&e.deleteTexture(this.pickingTexture);var o=e.createTexture();o&&(e.bindTexture(e.TEXTURE_2D,o),e.texImage2D(e.TEXTURE_2D,0,e.RGBA,r,i,0,e.RGBA,e.UNSIGNED_BYTE,null),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MIN_FILTER,e.NEAREST),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MAG_FILTER,e.NEAREST),e.framebufferTexture2D(e.FRAMEBUFFER,e.COLOR_ATTACHMENT0,e.TEXTURE_2D,o,0),this.pickingTexture=o),this.pickingDepthBuffer&&e.deleteRenderbuffer(this.pickingDepthBuffer);var s=e.createRenderbuffer();return s&&(e.bindRenderbuffer(e.RENDERBUFFER,s),e.renderbufferStorage(e.RENDERBUFFER,e.DEPTH_COMPONENT16,r,i),e.framebufferRenderbuffer(e.FRAMEBUFFER,e.DEPTH_ATTACHMENT,e.RENDERBUFFER,s),this.pickingDepthBuffer=s),e.bindFramebuffer(e.FRAMEBUFFER,null),this}},{key:"bindCameraHandlers",value:function(){var e=this;return this.activeListeners.camera=function(){e.refreshMatrices(),e.labelRenderer.labelsDirty=!0,e.scheduleRender()},this.activeListeners.cameraAnimationStart=function(r){var i=r.from,o=r.to;i.ratio!==o.ratio&&e.stateManager.setGraphState({isZooming:!0})},this.activeListeners.cameraAnimationEnd=function(){e.stateManager.setGraphState({isZooming:!1})},this.camera.on("updated",this.activeListeners.camera),this.camera.on("animationStart",this.activeListeners.cameraAnimationStart),this.camera.on("animationEnd",this.activeListeners.cameraAnimationEnd),this}},{key:"unbindCameraHandlers",value:function(){return this.camera.removeListener("updated",this.activeListeners.camera),this.camera.removeListener("animationStart",this.activeListeners.cameraAnimationStart),this.camera.removeListener("animationEnd",this.activeListeners.cameraAnimationEnd),this}},{key:"getHitAtPosition",value:function(e){var r;if(this.contextLost)return null;var i=this.webGLContext;i.bindFramebuffer(i.FRAMEBUFFER,this.pickingFrameBuffer);var o=Ii(i,this.pickingFrameBuffer,e.x,e.y,this.internals.pixelRatio,this.internals.settings.pickingDownSizingRatio),s=Oa.apply(void 0,q(o));return(r=this.pickingState.lookup[s])!==null&&r!==void 0?r:null}},{key:"bindEventHandlers",value:function(){return Mf(this.internals,this.mouseCaptor,this.touchCaptor,this.activeListeners),this}},{key:"bindGraphHandlers",value:function(){var e=this;return Gf({graph:this.internals.graph,edgeGroups:this.edgeGroups,updateNode:this.updateNode.bind(this),removeNode:this.removeNode.bind(this),addEdge:this.addEdge.bind(this),updateEdge:this.updateEdge.bind(this),removeEdge:this.removeEdge.bind(this),clearEdgeState:this.clearEdgeState.bind(this),clearNodeState:this.clearNodeState.bind(this),clearEdgeIndices:this.clearEdgeIndices.bind(this),clearNodeIndices:this.clearNodeIndices.bind(this),refresh:this.refresh.bind(this),scheduleProcess:function(){e.pendingProcess="full",e.scheduleRender()},markNodesDirty:function(i){e.internals.nodeStyleAnalysis.dependency==="graph-state"&&e.stateManager.markNodesDirty(i)}},this.activeListeners),this}},{key:"unbindGraphHandlers",value:function(){zf(this.internals.graph,this.activeListeners)}},{key:"getNodeShapeId",value:function(e){return this.internals.nodeShapeMap&&this.internals.nodeGlobalShapeIds&&e.shape&&e.shape in this.internals.nodeShapeMap?this.internals.nodeGlobalShapeIds[this.internals.nodeShapeMap[e.shape]]:hn(e.shape||"circle")}},{key:"processNodes",value:function(){var e=this,r=this.internals.graph,i=this.internals.settings,o=this.getDimensions(),s=i.autoRescale,l=i.autoRescaleContent,u=this.nodeExtent;if(s===!1){var d=o.width,c=o.height;u={x:[-d/2,d/2],y:[-c/2,c/2]}}else(s!=="once"||!this.autoRescaleFrozen)&&(u=this.computeNodeExtent(),l!=="positions"&&!this.customBBox&&(u=Wf({extent:u,coords:this.nodeGraphCoords,nodeData:this.internals.nodeDataCache,dimensions:o,stagePadding:this.getStagePadding(),zoomToSizeRatioFunction:i.zoomToSizeRatioFunction,itemSizesReference:i.itemSizesReference,fitLabels:l==="labels",nodeLabelBox:function(V,W){return e.labelRenderer.nodeLabelBox(V,W)}})),s==="once"&&(this.autoRescaleFrozen=!0));this.nodeExtent=u,this.normalizationFunction=Zn(this.customBBox||this.nodeExtent);var h=new us,f=Qe(h.getState(),o,this.getGraphDimensions(),this.getStagePadding());this.labelRenderer.labelGrid.resizeAndClear(o,i.labelGridCellSize),this.labelRenderer.edgeAnchorGrid.resizeAndClear(o,i.labelGridCellSize);var g=i.renderEdgeLabels&&i.edgeLabelAnchors==="allNodes",m=!1;ga(this.pickingState,"node");for(var v=r.nodes(),p=0,b=v.length;p<b;p++){var y=v[p],_=this.internals.nodeDataCache[y],x=this.nodeGraphCoords[y];_.x=x.x,_.y=x.y,this.normalizationFunction.applyTo(_),_.visibility!==this.prevNodeVisibilities[y]&&(m=!0),typeof _.label=="string"&&_.visibility!=="hidden"&&_.labelVisibility!=="hidden"&&this.labelRenderer.labelGrid.add(y,_.size,this.framedGraphToViewport(_,{matrix:f})),g&&_.visibility!=="hidden"&&this.labelRenderer.edgeAnchorGrid.add(y,_.size,this.framedGraphToViewport(_,{matrix:f}))}this.labelRenderer.labelGrid.organize(),this.labelRenderer.edgeAnchorGrid.organize(),this.nodeProgram.reallocate(v.length);var T=0;this.depthRanges.nodes={},this.nodeBaseDepth={};var w=this.internals.nodeDataCache,S=z(this.depthLayers),D;try{for(S.s();!(D=S.n()).done;){var k=D.value,R=this.itemBuckets.nodes.getSorted(k,function(G){return w[G].zIndex});if(R.length!==0){this.depthRanges.nodes[k]=[{offset:T,count:R.length}];var E=z(R),C;try{for(E.s();!(C=E.n()).done;){var L=C.value;this.nodeBaseDepth[L]=k,gs(this.pickingState,"node",L),this.addNodeToProgram(L,T++)}}catch(G){E.e(G)}finally{E.f()}}}}catch(G){S.e(G)}finally{S.f()}this.nodeProgram.invalidateBuffers();for(var I=0,M=v.length;I<M;I++)this.prevNodeVisibilities[v[I]]=this.internals.nodeDataCache[v[I]].visibility;this.labelRenderer.processWebGLLabels(v);var N=z(this.customLayerPrograms.values()),F;try{for(N.s();!(F=N.n()).done;){var P=F.value.program;P.cacheData&&P.cacheData()}}catch(G){N.e(G)}finally{N.f()}return m}},{key:"processEdges",value:function(){var e=this.internals.graph,r=e.edges();this.edgeProgram.reallocate(r.length);var i=0;ga(this.pickingState,"edge"),this.depthRanges.edges={},this.edgeBaseDepth={};var o=this.internals.edgeDataCache,s=z(this.depthLayers),l;try{for(s.s();!(l=s.n()).done;){var u=l.value,d=this.itemBuckets.edges.getSorted(u,function(g){return o[g].zIndex});if(d.length!==0){this.depthRanges.edges[u]=[{offset:i,count:d.length}];var c=z(d),h;try{for(c.s();!(h=c.n()).done;){var f=h.value;this.edgeBaseDepth[f]=u,gs(this.pickingState,"edge",f),this.addEdgeToProgram(f,i++)}}catch(g){c.e(g)}finally{c.f()}}}}catch(g){s.e(g)}finally{s.f()}this.edgeProgram.invalidateBuffers()}},{key:"updateNodeDepthRanges",value:function(e,r,i){var o=this.nodeProgramIndex[e];o!==void 0&&(cr(this.depthRanges.nodes,r,o),hr(this.depthRanges.nodes,i,o))}},{key:"updateEdgeDepthRanges",value:function(e,r,i){var o=this.edgeProgramIndex[e];o!==void 0&&(cr(this.depthRanges.edges,r,o),hr(this.depthRanges.edges,i,o))}},{key:"handleSettingsUpdate",value:function(){var e=this,r=this.internals.settings;return this.camera.minRatio=r.minCameraRatio,this.camera.maxRatio=r.maxCameraRatio,this.camera.enabledZooming=r.enableCameraZooming,this.camera.enabledPanning=r.enableCameraPanning,this.camera.enabledRotation=r.enableCameraRotation,r.cameraPanBoundaries?this.camera.constrainState=function(i){return e.cleanCameraState(i,r.cameraPanBoundaries&&ne(r.cameraPanBoundaries)==="object"?r.cameraPanBoundaries:{})}:this.camera.constrainState=null,this.camera.setState(this.camera.getState()),this.mouseLayer.style.touchAction=r.gestureTarget==="graph"?"none":r.gestureTarget==="shared"?"pan-x pan-y":"auto",r.gestureTarget!=="shared"&&this.gestureHint&&(this.gestureHint.kill(),this.gestureHint=null),this.mouseCaptor.setSettings(this.internals.settings),this.touchCaptor.setSettings(this.internals.settings),this}},{key:"cleanCameraState",value:function(e){var r=arguments.length>1&&arguments[1]!==void 0?arguments[1]:{},i=r.tolerance,o=i===void 0?0:i,s=r.boundaries,l=U({},e),u=s||this.nodeExtent,d=re(u.x,2),c=d[0],h=d[1],f=re(u.y,2),g=f[0],m=f[1],v=[this.graphToViewport({x:c,y:g},{cameraState:e}),this.graphToViewport({x:h,y:g},{cameraState:e}),this.graphToViewport({x:c,y:m},{cameraState:e}),this.graphToViewport({x:h,y:m},{cameraState:e})],p=1/0,b=-1/0,y=1/0,_=-1/0;v.forEach(function(L){var I=L.x,M=L.y;p=Math.min(p,I),b=Math.max(b,I),y=Math.min(y,M),_=Math.max(_,M)});var x=b-p,T=_-y,w=this.getDimensions(),S=w.width,D=w.height,k=0,R=0;if(x>=S?b<S-o?k=b-(S-o):p>o&&(k=p-o):b>S+o?k=b-(S+o):p<-o&&(k=p+o),T>=D?_<D-o?R=_-(D-o):y>o&&(R=y-o):_>D+o?R=_-(D+o):y<-o&&(R=y+o),k||R){var E=this.viewportToFramedGraph({x:0,y:0},{cameraState:e}),C=this.viewportToFramedGraph({x:k,y:R},{cameraState:e});k=C.x-E.x,R=C.y-E.y,l.x+=k,l.y+=R}return l}},{key:"refreshMatrices",value:function(){var e=this.camera.getState(),r=this.getDimensions(),i=this.getGraphDimensions(),o=this.getStagePadding();this.matrix=Qe(e,r,i,o),this.invMatrix=Qe(e,r,i,o,!0),this.correctionRatio=ki(this.matrix,e,r),this.graphToViewportRatio=this.getGraphToViewportRatio()}},{key:"processData",value:function(){var e;this.emit("beforeProcess"),(e=this.internals.attachmentManager)===null||e===void 0||e.clear();var r=U({},this.pickingState.idsByKind),i=this.processNodes();(this.pendingProcess==="full"||i)&&this.processEdges(),kf(this.pickingState,this.internals),Cf(r,this.pickingState.idsByKind)||this.internals.hoverResolver.invalidate(),this.pendingProcess="none",this.emit("afterProcess")}},{key:"render",value:function(){var e=this;if(this.contextLost)return this;this.emit("beforeRender");var r=function(){return e.internals.hoverResolver.frameRendered(),e.emit("afterRender"),e};if(this.renderFrame&&(cancelAnimationFrame(this.renderFrame),this.renderFrame=null),this.resize(),(this.pendingProcess!=="none"||this.needToRefreshState)&&(this.labelRenderer.labelsDirty=!0),this.pendingProcess!=="none"&&this.processData(),this.needToRefreshState&&this.refreshState(),this.needToRefreshState=!1,this.stateManager.clearDirtyTracking(),this.pendingProcess!=="none"&&this.processData(),this.clear(),this.resetWebGLTexture(),!this.internals.graph.order)return r();var i=this.mouseCaptor,o=this.camera.isAnimating()||i.isMoving||i.draggedEvents||i.currentWheelDirection;if(this.refreshMatrices(),this.frameId++,this.internals.settings.renderEdgeLabels&&!this.internals.edgeLabelProgram){var s=this.createEdgeLabelPrograms(),l=s.labelProgram,u=s.labelBackgroundProgram;this.internals.edgeLabelProgram=l,this.internals.edgeLabelBackgroundProgram=u}var d=this.internals.settings.DEBUG_logRenderStats?this.getDebugPrograms():null;d&&d.forEach(function(K){return K.resetDebugStats()}),this.internals.settings.DEBUG_gpuTimerQueries&&this.beginGpuTimerQuery(),this.internals.nodeFrameTexture.ensureCapacity(this.internals.nodeDataTexture.getCapacity()),this.internals.edgeFrameTexture.ensureCapacity(this.internals.edgeDataTexture.getCapacity());var c=this.getRenderParams(),h=ye.edge.writesPickingThisFrame(this.internals)?c:U(U({},c),{},{pickingFrameBuffer:null});this.labelRenderer.resetFrame();var f=this.webGLContext,g=Math.ceil(this.width*this.internals.pixelRatio/this.internals.settings.pickingDownSizingRatio),m=Math.ceil(this.height*this.internals.pixelRatio/this.internals.settings.pickingDownSizingRatio);if(f.bindFramebuffer(f.FRAMEBUFFER,this.pickingFrameBuffer),f.viewport(0,0,g,m),f.clear(f.COLOR_BUFFER_BIT|f.DEPTH_BUFFER_BIT),f.bindFramebuffer(f.FRAMEBUFFER,null),f.viewport(0,0,this.width*this.internals.pixelRatio,this.height*this.internals.pixelRatio),f.clear(f.COLOR_BUFFER_BIT|f.DEPTH_BUFFER_BIT),this.internals.nodeDataTexture.upload(),this.internals.edgeDataTexture.upload(),this.nodeProgram.uploadLayerTexture(),this.edgeProgram.uploadAttributeTexture(),this.emit("afterTexturesUpload"),this.internals.nodeDataTexture.bind(Ss),this.internals.edgeDataTexture.bind(Es),this.edgeFramePass.run(c,this.internals.edgeFrameTexture,this.internals.edgeDataTexture.getHighWaterMark(),this.edgeProgram.getAttributeTexture(),this.nodeProgram.getAttributeTexture()),this.internals.edgeFrameTexture.bind(_s),this.internals.settings.renderLabels){this.labelRenderer.computeDisplayedNodeLabels();var v=this.labelRenderer.buildFramePassPoints(),p=v.data,b=v.count;this.nodeFramePass.run(p,b,this.internals.nodeFrameTexture,c,this.nodeProgram.getAttributeTexture()),this.internals.nodeFrameTexture.bind(Ts)}this.internals.settings.renderEdgeLabels&&this.labelRenderer.computeDisplayedEdgeLabels();var y=z(this.customLayerPrograms.values()),_;try{for(y.s();!(_=y.n()).done;){var x=_.value.program;x.preRender&&x.preRender(c)}}catch(K){y.e(K)}finally{y.f()}f.bindFramebuffer(f.FRAMEBUFFER,null),f.viewport(0,0,this.width*this.internals.pixelRatio,this.height*this.internals.pixelRatio),f.blendFunc(f.ONE,f.ONE_MINUS_SRC_ALPHA);var T=!this.internals.settings.hideLabelsOnMove||!o,w=z(this.depthLayers),S;try{for(w.s();!(S=w.n()).done;){var D=S.value,k=z(this.customLayerPrograms.values()),R;try{for(k.s();!(R=k.n()).done;){var E=R.value;E.depth===D&&E.program.render(c)}}catch(K){k.e(K)}finally{k.f()}var C=this.depthRanges.edges[D];if(C&&(!this.internals.settings.hideEdgesOnMove||!o)){var L=z(C),I;try{for(L.s();!(I=L.n()).done;){var M=I.value,N=M.offset,F=M.count;F>0&&this.edgeProgram.render(h,N,F)}}catch(K){L.e(K)}finally{L.f()}}this.internals.settings.renderEdgeLabels&&T&&(this.labelRenderer.renderEdgeLabelBackgrounds(ye.edgeLabel.writesPickingThisFrame(this.internals)?c:U(U({},c),{},{pickingFrameBuffer:null}),D),this.labelRenderer.renderEdgeLabels(c,D)),this.labelRenderer.cacheAttachments(D),this.labelRenderer.renderBackdrops(U(U({},c),{},{pickingFrameBuffer:null}),D);var P=this.depthRanges.nodes[D];if(P){var G=z(P),V;try{for(G.s();!(V=G.n()).done;){var W=V.value,Z=W.offset,j=W.count;j>0&&this.nodeProgram.render(c,Z,j)}}catch(K){G.e(K)}finally{G.f()}}T&&(this.labelRenderer.renderAttachments(U(U({},c),{},{pickingFrameBuffer:null}),D),this.labelRenderer.renderLabelBackgrounds(ye.nodeLabel.writesPickingThisFrame(this.internals)?c:U(U({},c),{},{pickingFrameBuffer:null}),D),this.internals.settings.renderLabels&&this.labelRenderer.renderWebGLLabels(c,D))}}catch(K){w.e(K)}finally{w.f()}return this.labelRenderer.labelsDirty=!1,this.internals.settings.DEBUG_displayPickingLayer&&(f.bindFramebuffer(f.READ_FRAMEBUFFER,this.pickingFrameBuffer),f.bindFramebuffer(f.DRAW_FRAMEBUFFER,null),f.blitFramebuffer(0,0,g,m,0,0,this.width*this.internals.pixelRatio,this.height*this.internals.pixelRatio,f.COLOR_BUFFER_BIT,f.NEAREST)),this.internals.settings.DEBUG_gpuTimerQueries&&this.endGpuTimerQuery(),this.pollGpuTimerQueries(),d&&this.logRenderStats(d),r()}},{key:"getDebugPrograms",value:function(){return[this.nodeProgram,this.edgeProgram,this.internals.labelProgram,this.internals.edgeLabelProgram,this.internals.edgeLabelBackgroundProgram,this.internals.backdropProgram,this.internals.labelBackgroundProgram,this.internals.attachmentProgram].filter(function(e){return e!==null})}},{key:"logRenderStats",value:function(e){var r={},i=z(e),o;try{for(i.s();!(o=i.n()).done;){var s=o.value;r[s.constructor.name]=U({},s.debugStats)}}catch(l){i.e(l)}finally{i.f()}console.log("[sigma] DEBUG_logRenderStats: frame #".concat(this.frameId)),console.table(r)}},{key:"getGpuTimerExtension",value:function(){return this.gpuTimerExt===void 0&&(this.gpuTimerExt=this.webGLContext.getExtension("EXT_disjoint_timer_query_webgl2"),this.gpuTimerExt||console.warn("Sigma: DEBUG_gpuTimerQueries is enabled, but this browser/driver doesn't support EXT_disjoint_timer_query_webgl2.")),this.gpuTimerExt}},{key:"beginGpuTimerQuery",value:function(){var e=this.getGpuTimerExtension();if(e){var r=this.webGLContext,i=r.createQuery();i&&(r.beginQuery(e.TIME_ELAPSED_EXT,i),this.activeGpuTimerQuery=i)}}},{key:"endGpuTimerQuery",value:function(){!this.gpuTimerExt||!this.activeGpuTimerQuery||(this.webGLContext.endQuery(this.gpuTimerExt.TIME_ELAPSED_EXT),this.pendingGpuTimerQueries.push({query:this.activeGpuTimerQuery,frameId:this.frameId}),this.activeGpuTimerQuery=null)}},{key:"pollGpuTimerQueries",value:function(){if(this.pendingGpuTimerQueries.length!==0){var e=this.webGLContext,r=this.gpuTimerExt;if(!r){this.pendingGpuTimerQueries.forEach(function(c){var h=c.query;return e.deleteQuery(h)}),this.pendingGpuTimerQueries=[];return}var i=e.getParameter(r.GPU_DISJOINT_EXT),o=[],s=z(this.pendingGpuTimerQueries),l;try{for(s.s();!(l=s.n()).done;){var u=l.value;if(!e.getQueryParameter(u.query,e.QUERY_RESULT_AVAILABLE)){o.push(u);continue}if(!i){var d=e.getQueryParameter(u.query,e.QUERY_RESULT);console.log("[sigma] DEBUG_gpuTimerQueries: frame #".concat(u.frameId," GPU time = ").concat((d/1e6).toFixed(2),"ms"))}e.deleteQuery(u.query)}}catch(c){s.e(c)}finally{s.f()}this.pendingGpuTimerQueries=o}}},{key:"postEvaluateNode",value:function(e,r,i){var o=e;o.x===void 0&&(o.x=r.x),o.y===void 0&&(o.y=r.y),e.highlighted=i.isHighlighted;for(var s=0,l=this.nodeVariableEntries.length;s<l;s++){var u,d,c=re(this.nodeVariableEntries[s],2),h=c[0],f=c[1];o[h]=(u=(d=o[h])!==null&&d!==void 0?d:r[h])!==null&&u!==void 0?u:f.default}}},{key:"addNode",value:function(e){var r=this.internals.graph.getNodeAttributes(e),i=this.stateManager.getNodeState(e),o=this.internals.nodeDataCache[e]||{};if(jn(this.stylesDeclaration.nodes,r,i,this.stateManager.graphState,this.internals.graph,o),this.postEvaluateNode(o,r,i),this.nodeReducer){var s=this.nodeReducer(e,o,r,i,this.stateManager.graphState,this.internals.graph);o=U(U({},o),s)}if(typeof o.x!="number"||typeof o.y!="number")throw new Error('Sigma: could not find a valid position (x, y) for node "'.concat(e,'". ')+"Provide coordinates via node attributes, styles, or a nodeReducer.");this.internals.nodeShapeMap?(!o.shape||!(o.shape in this.internals.nodeShapeMap))&&(o.shape=Object.keys(this.internals.nodeShapeMap)[0]):this.nodeShapeSlug&&(o.shape=this.nodeShapeSlug),this.internals.nodeDataCache[e]=o,this.nodeGraphCoords[e]={x:o.x,y:o.y},lt(this.internals.nodesWithForcedLabels,e,et(o)),lt(this.internals.nodesWithBackdrop,e,dr(o)),this.itemBuckets.nodes.set(e,o.depth)}},{key:"updateNode",value:function(e){this.addNode(e);var r=this.internals.nodeDataCache[e];this.normalizationFunction.applyTo(r)}},{key:"removeNode",value:function(e){ps(this.pickingState,"node",e),this.itemBuckets.nodes.remove(e),delete this.internals.nodeDataCache[e],delete this.nodeGraphCoords[e],delete this.nodeProgramIndex[e],this.internals.nodeDataTexture.free(e),this.internals.dragManager.removeNode(e),this.stateManager.removeNode(e),this.internals.nodesWithForcedLabels.delete(e),this.internals.nodesWithBackdrop.delete(e)}},{key:"postEvaluateEdge",value:function(e,r){for(var i=e,o=0,s=this.edgeVariableEntries.length;o<s;o++){var l,u,d=re(this.edgeVariableEntries[o],2),c=d[0],h=d[1];i[c]=(l=(u=i[c])!==null&&u!==void 0?u:r[c])!==null&&l!==void 0?l:h.default}}},{key:"applyEdgeSpread",value:function(e,r,i){var o;if(!(i.parallelCount<=1)){var s=this.internals.graph.source(e),l=this.internals.graph.target(e),u=s===l,d=u?r.selfLoopPath||r.path:r.parallelPath||r.path,c=d?this.edgePathsByName.get(d):void 0;if(c!=null&&c.spread){var h=(o=r.parallelSpread)!==null&&o!==void 0?o:.25,f=c.spread.compute(i.parallelIndex,i.parallelCount,h);!u&&this.internals.graph.isDirected(e)&&s>l&&(f=-f),r[c.spread.variable]=f}}}},{key:"addEdge",value:function(e){var r=this.internals.graph.getEdgeAttributes(e),i=this.stateManager.getEdgeState(e),o={};if(qn(this.stylesDeclaration.edges,r,i,this.stateManager.graphState,this.internals.graph,o),this.postEvaluateEdge(o,r),this.edgeReducer){var s=this.edgeReducer(e,o,r,i,this.stateManager.graphState,this.internals.graph);o=U(U({},o),s)}this.applyEdgeSpread(e,o,i),this.internals.edgeDataCache[e]=o,lt(this.internals.edgesWithForcedLabels,e,et(o)),this.itemBuckets.edges.set(e,o.depth)}},{key:"updateEdge",value:function(e){this.addEdge(e)}},{key:"removeEdge",value:function(e){this.itemBuckets.edges.remove(e),delete this.internals.edgeDataCache[e],delete this.edgeProgramIndex[e],delete this.edgeTextureIndexCache[e],this.internals.edgeDataTexture.free(e),ps(this.pickingState,"edge",e),this.stateManager.removeEdge(e),this.internals.edgesWithForcedLabels.delete(e)}},{key:"clearNodeIndices",value:function(){var e;this.labelRenderer.resetLabelGrid(),this.autoRescaleFrozen||(this.nodeExtent={x:[0,1],y:[0,1]}),this.internals.nodeDataCache={},this.nodeGraphCoords={},this.nodeProgramIndex={},(e=this.internals.nodeDataTexture)===null||e===void 0||e.clear(),this.internals.nodesWithForcedLabels.clear(),this.internals.nodesWithBackdrop.clear(),this.prevNodeVisibilities={},this.itemBuckets.nodes.clearAll(),this.depthRanges.nodes={},this.nodeBaseDepth={}}},{key:"clearEdgeIndices",value:function(){var e;this.internals.edgeDataCache={},this.edgeProgramIndex={},this.edgeTextureIndexCache={},(e=this.internals.edgeDataTexture)===null||e===void 0||e.clear(),this.internals.edgesWithForcedLabels.clear(),this.itemBuckets.edges.clearAll(),this.depthRanges.edges={},this.edgeBaseDepth={},this.edgeGroups.clear()}},{key:"clearIndices",value:function(){this.clearEdgeIndices(),this.clearNodeIndices()}},{key:"clearNodeState",value:function(){this.labelRenderer.resetFrame(),this.internals.nodesWithBackdrop.clear(),this.internals.dragManager.clear(),this.autoRescaleFrozen=!1,this.stateManager.clearNodes(),ga(this.pickingState,"node")}},{key:"clearEdgeState",value:function(){this.labelRenderer.clearEdgeLabels(),this.stateManager.clearEdges(),ga(this.pickingState,"edge")}},{key:"clearState",value:function(){this.clearEdgeState(),this.clearNodeState(),this.stateManager.resetGraphState()}},{key:"addNodeToProgram",value:function(e,r){var i,o=this.internals.nodeDataCache[e];this.internals.nodeDataTexture.allocate(e),(i=this.internals.nodeDataTexture).updateNode.apply(i,[e,o.x,o.y,o.size,this.getNodeShapeId(o)].concat(q(Yn(o)),[o.color]));var s=this.internals.nodeDataTexture.getIndex(e);this.nodeProgram.process(gt(this.pickingState,"node",e),r,o,s),this.nodeProgramIndex[e]=r}},{key:"addEdgeToProgram",value:function(e,r){var i,o,s=this.internals.edgeDataCache[e],l=this.internals.graph.source(e),u=this.internals.graph.target(e),d=this.internals.edgeDataTexture.allocate(e);this.edgeTextureIndexCache[e]=d;var c=l===u,h=!c&&((i=(o=this.stateManager.getEdgeState(e))===null||o===void 0?void 0:o.parallelCount)!==null&&i!==void 0?i:1)>1,f=this.edgeProgram.resolveEdgeIds(s,c,h),g=f.pathId,m=f.headId,v=f.tailId,p=f.headLengthRatio,b=f.tailLengthRatio;this.internals.edgeDataTexture.updateEdge(e,this.internals.nodeDataTexture.getIndex(l),this.internals.nodeDataTexture.getIndex(u),s.size,p,b,g,m,v),this.edgeProgram.process(gt(this.pickingState,"edge",e),r,this.internals.nodeDataCache[l],this.internals.nodeDataCache[u],s,d),this.edgeProgramIndex[e]=r}},{key:"getRenderParams",value:function(){return{frameId:this.frameId,matrix:this.matrix,invMatrix:this.invMatrix,width:this.width,height:this.height,pixelRatio:this.internals.pixelRatio,zoomRatio:this.camera.ratio,cameraAngle:this.camera.angle,sizeRatio:1/this.scaleSize(),correctionRatio:this.correctionRatio,downSizingRatio:this.internals.settings.pickingDownSizingRatio,minEdgeThickness:this.internals.settings.minEdgeThickness,antiAliasingFeather:this.internals.settings.antiAliasingFeather,nodePickingPadding:this.internals.settings.nodePickingPadding,edgePickingPadding:this.internals.settings.edgePickingPadding,labelPickingPadding:this.internals.settings.labelPickingPadding,nodeDataTextureUnit:Ss,nodeDataTextureWidth:this.internals.nodeDataTexture.getTextureWidth(),nodeFrameTextureUnit:Ts,nodeFrameTextureWidth:this.internals.nodeFrameTexture.getTextureWidth(),edgeDataTextureUnit:Es,edgeDataTextureWidth:this.internals.edgeDataTexture.getTextureWidth(),edgeFrameTextureUnit:_s,edgeFrameTextureWidth:this.internals.edgeFrameTexture.getTextureWidth(),pickingFrameBuffer:this.pickingFrameBuffer,labelPixelSnapping:this.internals.settings.labelPixelSnapping?1:0}}},{key:"getStagePadding",value:function(){var e=this.internals.settings,r=e.stagePadding,i=e.autoRescale;return i&&r||0}},{key:"getLayerElement",value:function(e){if(e==="mouse")return this.mouseLayer;var r=this.extraElements[e];if(!r)throw new Error('Sigma: layer "'.concat(e,'" does not exist'));return r}},{key:"initWebGLContext",value:function(){var e=this,r=this.createWebGLContext("stage");this.stageCanvas=this.extraElements.stage,this.webGLContext=r,this.stageCanvas.addEventListener("webglcontextlost",function(i){e.webGLContext&&(i.preventDefault(),e.contextLost=!0,e.renderFrame&&(cancelAnimationFrame(e.renderFrame),e.renderFrame=null),e.gpuTimerExt=void 0,e.activeGpuTimerQuery=null,e.pendingGpuTimerQueries=[],e.emit("webglContextLost"))}),this.stageCanvas.addEventListener("webglcontextrestored",function(){requestAnimationFrame(function(){e.webGLContext&&!e.webGLContext.isContextLost()&&e.restoreWebGLContext()})}),this.initPickingFramebuffer()}},{key:"initPickingFramebuffer",value:function(){var e=this.webGLContext,r=e.createFramebuffer();if(!r)throw new Error("Sigma: cannot create picking frame buffer");e.bindFramebuffer(e.FRAMEBUFFER,r);var i=e.createTexture();if(!i)throw new Error("Sigma: cannot create picking texture");e.bindTexture(e.TEXTURE_2D,i),e.texImage2D(e.TEXTURE_2D,0,e.RGBA,1,1,0,e.RGBA,e.UNSIGNED_BYTE,null),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MIN_FILTER,e.NEAREST),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MAG_FILTER,e.NEAREST),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_S,e.CLAMP_TO_EDGE),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_T,e.CLAMP_TO_EDGE),e.framebufferTexture2D(e.FRAMEBUFFER,e.COLOR_ATTACHMENT0,e.TEXTURE_2D,i,0);var o=e.createRenderbuffer();if(!o)throw new Error("Sigma: cannot create picking depth buffer");if(e.bindRenderbuffer(e.RENDERBUFFER,o),e.renderbufferStorage(e.RENDERBUFFER,e.DEPTH_COMPONENT16,1,1),e.framebufferRenderbuffer(e.FRAMEBUFFER,e.DEPTH_ATTACHMENT,e.RENDERBUFFER,o),e.checkFramebufferStatus(e.FRAMEBUFFER)!==e.FRAMEBUFFER_COMPLETE)throw new Error("Sigma: picking framebuffer is not complete");e.bindFramebuffer(e.FRAMEBUFFER,null),this.pickingFrameBuffer=r,this.pickingTexture=i,this.pickingDepthBuffer=o}},{key:"initPrograms",value:function(e,r){var i=this,o=this.webGLContext,s=Qo(o,this.pickingFrameBuffer,i,e?.nodes,r.antialiasNodes),l=s.nodeProgram,u=s.labelProgram,d=s.backdropProgram,c=s.labelBackgroundProgram,h=s.attachmentProgram,f=s.framePass,g=s.shapeSlug,m=s.shapeNameToIndex,v=s.shapeGlobalIds,p=s.variables;this.nodeProgram=l,this.nodeFramePass=f,this.nodeVariableEntries=Object.entries(p),g&&(this.nodeShapeSlug=g);var b=Jo(o,this.pickingFrameBuffer,i,e?.edges,r.antialiasEdges,e?.nodes),y=b.edgeProgram,_=b.createLabelPrograms,x=b.framePass,T=b.variables,w=b.paths;return this.createEdgeLabelPrograms=_,this.edgeProgram=y,this.edgeFramePass=x,this.edgeVariableEntries=Object.entries(T),this.edgePathsByName=new Map(w.map(function(S){return[S.name,S]})),{labelProgram:u,edgeLabelProgram:null,edgeLabelBackgroundProgram:null,backdropProgram:d,labelBackgroundProgram:c,attachmentProgram:h,nodeShapeMap:m??null,nodeGlobalShapeIds:v??null}}},{key:"restoreWebGLContext",value:function(){var e,r,i,o,s,l=this.internals;this.initPickingFramebuffer(),(e=l.nodeDataTexture)===null||e===void 0||e.restore(),(r=l.nodeFrameTexture)===null||r===void 0||r.restore(),(i=l.edgeDataTexture)===null||i===void 0||i.restore(),(o=l.edgeFrameTexture)===null||o===void 0||o.restore(),(s=l.attachmentManager)===null||s===void 0||s.restore(),l.hoverResolver.reset(),Object.assign(l,this.initPrograms(l.primitives,l.settings));var u=z(this.customLayerPrograms.values()),d;try{for(u.s();!(d=u.n()).done;){var c=d.value;c.program.kill(),c.program=c.factory(this.webGLContext)}}catch(h){u.e(h)}finally{u.f()}this.contextLost=!1,this.emit("webglContextRestored"),this.refresh()}},{key:"createLayer",value:function(e,r){var i=arguments.length>2&&arguments[2]!==void 0?arguments[2]:{};if(this.extraElements[e])throw new Error('Sigma: a layer named "'.concat(e,'" already exists'));var o=Nt(r,{position:"absolute"},{class:"sigma-".concat(e)});return i.style&&Object.assign(o.style,i.style),this.extraElements[e]=o,"beforeLayer"in i&&i.beforeLayer?this.getLayerElement(i.beforeLayer).before(o):"afterLayer"in i&&i.afterLayer?this.getLayerElement(i.afterLayer).after(o):this.container.appendChild(o),o}},{key:"createCanvas",value:function(e){var r=arguments.length>1&&arguments[1]!==void 0?arguments[1]:{};return this.createLayer(e,"canvas",r)}},{key:"createWebGLContext",value:function(e){var r=arguments.length>1&&arguments[1]!==void 0?arguments[1]:{},i=this.createCanvas(e,r);r.hidden&&i.remove();var o=i.getContext("webgl2",U({preserveDrawingBuffer:!1,antialias:!1,depth:!0},r));if(!o)throw new Error("Sigma: WebGL 2 is not supported by your browser. Please use a modern browser (Chrome 56+, Firefox 51+, Safari 15+, Edge 79+).");return o.blendFunc(o.ONE,o.ONE_MINUS_SRC_ALPHA),o}},{key:"killLayer",value:function(e){if(e==="stage"||e==="mouse")throw new Error('Sigma: cannot kill built-in layer "'.concat(e,'"'));var r=this.extraElements[e];if(!r)throw new Error("Sigma: cannot kill layer ".concat(e,", which does not exist"));return r.remove(),delete this.extraElements[e],this}},{key:"getWebGLContext",value:function(){if(!this.webGLContext)throw new Error("Sigma: WebGL context is not available");return this.webGLContext}},{key:"getNodeDataTexture",value:function(){if(!this.internals.nodeDataTexture)throw new Error("Sigma: node data texture is not available");return this.internals.nodeDataTexture}},{key:"getNormalizationFunction",value:function(){return this.normalizationFunction}},{key:"addCustomLayerProgram",value:function(e,r,i){var o;if(!this.depthLayers.includes(r))throw new Error('Sigma: cannot add custom layer program at depth "'.concat(r,'", ')+"it must be declared in primitives.depthLayers. Current layers: ".concat(this.depthLayers.join(", ")));(o=this.customLayerPrograms.get(e))===null||o===void 0||o.program.kill();var s=i(this.webGLContext);return this.customLayerPrograms.set(e,{depth:r,factory:i,program:s}),s.cacheData&&s.cacheData(),this.scheduleRender(),this}},{key:"removeCustomLayerProgram",value:function(e){var r=this.customLayerPrograms.get(e);return r&&(r.program.kill(),this.customLayerPrograms.delete(e),this.scheduleRender()),this}},{key:"getCamera",value:function(){return this.camera}},{key:"setCamera",value:function(e){return this.camera.cancelAnimation(),this.unbindCameraHandlers(),this.camera=e,this.bindCameraHandlers(),this.scheduleRender(),this}},{key:"getContainer",value:function(){return this.container}},{key:"getGraph",value:function(){return this.internals.graph}},{key:"setGraph",value:function(e){return e===this.internals.graph?this:(this.stateManager.pruneNodes(function(r){return e.hasNode(r)}),this.stateManager.pruneEdges(function(r){return e.hasEdge(r)}),this.unbindGraphHandlers(),this.checkEdgesEventsFrame!==null&&(cancelAnimationFrame(this.checkEdgesEventsFrame),this.checkEdgesEventsFrame=null),this.internals.graph=e,this.autoRescaleFrozen=!1,this.bindGraphHandlers(),this.refresh(),this)}},{key:"getMouseCaptor",value:function(){return this.mouseCaptor}},{key:"getTouchCaptor",value:function(){return this.touchCaptor}},{key:"getDimensions",value:function(){return{width:this.width,height:this.height}}},{key:"getGraphDimensions",value:function(){var e=this.customBBox||this.nodeExtent;return{width:e.x[1]-e.x[0]||1,height:e.y[1]-e.y[0]||1}}},{key:"getNodeDisplayData",value:function(e){var r=this.internals.nodeDataCache[e];return r?Object.assign({},r):void 0}},{key:"getEdgeDisplayData",value:function(e){var r=this.internals.edgeDataCache[e];return r?Object.assign({},r):void 0}},{key:"getNodeState",value:function(e){return this.stateManager.getNodeState(e)}},{key:"getEdgeState",value:function(e){return this.stateManager.getEdgeState(e)}},{key:"getGraphState",value:function(){return this.stateManager.getGraphState()}},{key:"setNodeState",value:function(e,r){return this.stateManager.setNodeState(e,r),this}},{key:"setEdgeState",value:function(e,r){return this.stateManager.setEdgeState(e,r),this}},{key:"setGraphState",value:function(e){return this.stateManager.setGraphState(e),this}},{key:"_setPanning",value:function(e){this.stateManager.setGraphState({isPanning:e})}},{key:"_setZooming",value:function(e){this.stateManager.setGraphState({isZooming:e})}},{key:"_hasNodeDrag",value:function(){var e=this.internals.dragManager;return!!(e.pendingNode||e.session)}},{key:"_showGestureHint",value:function(e){var r=this.internals.settings;r.gestureTarget==="shared"&&(this.gestureHint=this.gestureHint||new qf(this.container),this.gestureHint.show(e,r))}},{key:"setNodesState",value:function(e,r){return this.stateManager.setNodesState(e,r),this}},{key:"setEdgesState",value:function(e,r){return this.stateManager.setEdgesState(e,r),this}},{key:"updateContainerCursor",value:function(){var e=this.stateManager.hovered,r=this.resolvedStageStyle.cursor||"";this.container.style.cursor=e&&Pf(this.internals,e)||r}},{key:"refreshStageStyle",value:function(){this.resolvedStageStyle=Ja(this.stylesDeclaration.stage,this.stateManager.graphState),this.resolvedStageStyle.background!==void 0&&(this.container.style.backgroundColor=this.resolvedStageStyle.background),this.updateContainerCursor()}},{key:"getNodeDisplayedLabels",value:function(){return new Set(this.labelRenderer.displayedNodeLabels)}},{key:"getEdgeDisplayedLabels",value:function(){return new Set(this.labelRenderer.displayedEdgeLabels)}},{key:"getSettings",value:function(){return U({},this.internals.settings)}},{key:"getSetting",value:function(e){return this.internals.settings[e]}},{key:"getStyles",value:function(){return U({},this.stylesDeclaration)}},{key:"getPrimitives",value:function(){return U({},this.internals.primitives)}},{key:"setSetting",value:function(e,r){return this.internals.settings[e]=r,Jn(this.internals.settings),this.handleSettingsUpdate(),this.scheduleRefresh(),this}},{key:"updateSetting",value:function(e,r){return this.setSetting(e,r(this.internals.settings[e])),this}},{key:"setSettings",value:function(e){return this.internals.settings=U(U({},this.internals.settings),e),Jn(this.internals.settings),this.handleSettingsUpdate(),this.scheduleRefresh(),this}},{key:"resize",value:function(e){var r=this.width,i=this.height;if(this.width=this.container.offsetWidth,this.height=this.container.offsetHeight,this.internals.pixelRatio=sn(),this.width===0)if(this.internals.settings.allowInvalidContainer)this.width=1;else throw new Error("Sigma: Container has no width. You can set the allowInvalidContainer setting to true to stop seeing this error.");if(this.height===0)if(this.internals.settings.allowInvalidContainer)this.height=1;else throw new Error("Sigma: Container has no height. You can set the allowInvalidContainer setting to true to stop seeing this error.");if(!e&&r===this.width&&i===this.height)return this;this.labelRenderer.labelsDirty=!0;for(var o=0,s=[this.mouseLayer].concat(q(Object.values(this.extraElements)));o<s.length;o++){var l=s[o];l.style.width=this.width+"px",l.style.height=this.height+"px"}return this.webGLContext&&(this.stageCanvas.setAttribute("width",this.width*this.internals.pixelRatio+"px"),this.stageCanvas.setAttribute("height",this.height*this.internals.pixelRatio+"px"),this.webGLContext.viewport(0,0,this.width*this.internals.pixelRatio,this.height*this.internals.pixelRatio)),this.emit("resize"),this}},{key:"clear",value:function(){return this.emit("beforeClear"),this.webGLContext.bindFramebuffer(WebGLRenderingContext.FRAMEBUFFER,null),this.webGLContext.clear(WebGLRenderingContext.COLOR_BUFFER_BIT),this.emit("afterClear"),this}},{key:"scheduleStateRefresh",value:function(){this.needToRefreshState=!0,this.scheduleRender()}},{key:"refreshState",value:function(){var e=this,r;this.stateManager.flushGraphStateFlags();var i=this.stateManager.graphStateChanged&&this.internals.nodeStyleAnalysis.dependency==="graph-state",o=this.stateManager.graphStateChanged&&this.edgeStyleAnalysis.dependency==="graph-state",s=!1;if(i)this.internals.graph.forEachNode(function(g){e.refreshNodeState(g)&&(s=!0)});else if(this.internals.nodeStyleAnalysis.dependency!=="static"){var l=z(this.stateManager.dirtyNodes),u;try{for(l.s();!(u=l.n()).done;){var d=u.value;this.refreshNodeState(d)&&(s=!0)}}catch(g){l.e(g)}finally{l.f()}}if(o)this.internals.graph.forEachEdge(function(g){e.refreshEdgeState(g)&&(s=!0)});else if(this.edgeStyleAnalysis.dependency!=="static"){var c=z(this.stateManager.dirtyEdges),h;try{for(c.s();!(h=c.n()).done;){var f=h.value;this.refreshEdgeState(f)&&(s=!0)}}catch(g){c.e(g)}finally{c.f()}}this.stateManager.graphStateChanged&&(r=this.stylesDeclaration)!==null&&r!==void 0&&r.stage&&this.refreshStageStyle(),this.stateManager.clearDirtyTracking(),s&&(this.pendingProcess="full")}},{key:"refreshNodeState",value:function(e){var r=this.internals.nodeDataCache[e];if(!r||this.nodeReducer){var i,o,s,l,u=(i=this.internals.nodeDataCache[e])===null||i===void 0?void 0:i.depth,d=(o=this.internals.nodeDataCache[e])===null||o===void 0?void 0:o.zIndex,c=(s=this.internals.nodeDataCache[e])===null||s===void 0?void 0:s.labelAttachment;this.updateNode(e);var h=this.internals.nodeDataCache[e];this.internals.attachmentManager&&h.labelAttachment!==c&&this.internals.attachmentManager.invalidateNode(e);var f;this.internals.nodeShapeMap&&this.internals.nodeGlobalShapeIds&&h.shape&&h.shape in this.internals.nodeShapeMap?f=this.internals.nodeGlobalShapeIds[this.internals.nodeShapeMap[h.shape]]:f=hn(h.shape||"circle"),(l=this.internals.nodeDataTexture).updateNode.apply(l,[e,h.x,h.y,h.size,f].concat(q(Yn(h)),[h.color])),u&&h.depth!==u&&this.updateNodeDepthRanges(e,u,h.depth);var g=this.nodeProgramIndex[e];return g!==void 0&&(this.addNodeToProgram(e,g),this.nodeProgram.invalidateBuffers()),d!==void 0&&h.zIndex!==d}var m=this.internals.graph.getNodeAttributes(e),v=this.stateManager.getNodeState(e),p=r.size,b=r.shape,y=r.depth,_=r.zIndex,x=r.labelAttachment,T=r.rotationAlignment,w=r.labelRotationAlignment,S=r.color;jn(this.stylesDeclaration.nodes,m,v,this.stateManager.graphState,this.internals.graph,r),this.postEvaluateNode(r,m,v);var D=this.nodeGraphCoords[e],k=r.x!==D.x||r.y!==D.y;if(k&&(D.x=r.x,D.y=r.y),this.normalizationFunction.applyTo(r),this.internals.nodeShapeMap?(!r.shape||!(r.shape in this.internals.nodeShapeMap))&&(r.shape=Object.keys(this.internals.nodeShapeMap)[0]):this.nodeShapeSlug&&(r.shape=this.nodeShapeSlug),this.internals.attachmentManager&&r.labelAttachment!==x&&this.internals.attachmentManager.invalidateNode(e),lt(this.internals.nodesWithForcedLabels,e,et(r)),lt(this.internals.nodesWithBackdrop,e,dr(r)),k||r.size!==p||r.shape!==b||r.rotationAlignment!==T||r.labelRotationAlignment!==w||r.color!==S){var R,E;this.internals.nodeShapeMap&&this.internals.nodeGlobalShapeIds&&r.shape&&r.shape in this.internals.nodeShapeMap?E=this.internals.nodeGlobalShapeIds[this.internals.nodeShapeMap[r.shape]]:E=hn(r.shape||"circle"),(R=this.internals.nodeDataTexture).updateNode.apply(R,[e,r.x,r.y,r.size,E].concat(q(Yn(r)),[r.color]))}this.itemBuckets.nodes.set(e,r.depth),r.depth!==y&&this.updateNodeDepthRanges(e,y,r.depth);var C=this.nodeProgramIndex[e];return C!==void 0&&(this.addNodeToProgram(e,C),this.nodeProgram.invalidateBuffers()),r.zIndex!==_}},{key:"refreshEdgeState",value:function(e){var r=this.internals.edgeDataCache[e];if(!r||this.edgeReducer){var i=r?.depth,o=r?.zIndex;this.updateEdge(e);var s=this.internals.edgeDataCache[e];i&&s.depth!==i&&this.updateEdgeDepthRanges(e,i,s.depth);var l=this.edgeProgramIndex[e];return l!==void 0&&(this.addEdgeToProgram(e,l),this.edgeProgram.invalidateBuffers()),o!==void 0&&s.zIndex!==o}var u=this.internals.graph.getEdgeAttributes(e),d=this.stateManager.getEdgeState(e),c=r.depth,h=r.zIndex,f=r.size,g=r.path,m=r.selfLoopPath,v=r.parallelPath,p=r.head,b=r.tail;qn(this.stylesDeclaration.edges,u,d,this.stateManager.graphState,this.internals.graph,r),this.postEvaluateEdge(r,u),this.applyEdgeSpread(e,r,d),lt(this.internals.edgesWithForcedLabels,e,et(r)),this.itemBuckets.edges.set(e,r.depth),r.depth!==c&&this.updateEdgeDepthRanges(e,c,r.depth);var y=this.edgeProgramIndex[e];if(y!==void 0){var _=r.size!==f||r.path!==g||r.selfLoopPath!==m||r.parallelPath!==v||r.head!==p||r.tail!==b;if(_)this.addEdgeToProgram(e,y),this.edgeProgram.invalidateBuffers();else{var x=this.internals.graph.source(e),T=this.internals.graph.target(e),w=this.internals.nodeDataCache[x],S=this.internals.nodeDataCache[T],D=this.edgeTextureIndexCache[e];this.edgeProgram.process(gt(this.pickingState,"edge",e),y,w,S,r,D),this.edgeProgram.invalidateBuffers()}}return r.zIndex!==h}},{key:"refresh",value:function(e){var r=this,i=e?.skipIndexation!==void 0?e?.skipIndexation:!1,o=e?.schedule!==void 0?e.schedule:!1,s=!e||!e.partialGraph;if(s)this.clearEdgeIndices(),this.clearNodeIndices(),this.internals.graph.forEachNode(function(w){return r.addNode(w)}),this.edgeGroups.rebuild(),this.internals.graph.forEachEdge(function(w){return r.addEdge(w)}),this.pendingProcess="full";else{for(var l,u,d=((l=e.partialGraph)===null||l===void 0?void 0:l.nodes)||[],c=0,h=d?.length||0;c<h;c++){var f,g,m=""+d[c],v=(f=this.internals.nodeDataCache[m])===null||f===void 0?void 0:f.labelAttachment;if(this.updateNode(m),this.internals.attachmentManager&&((g=this.internals.nodeDataCache[m])!==null&&g!==void 0&&g.labelAttachment||v)&&this.internals.attachmentManager.invalidateNode(m),i){var p=this.nodeProgramIndex[m];if(p===void 0)throw new Error('Sigma: node "'.concat(m,`" can't be repaint`));this.addNodeToProgram(m,p)}}i&&d.length>0&&(this.nodeProgram.invalidateBuffers(),this.labelRenderer.labelsDirty=!0);for(var b=(e==null||(u=e.partialGraph)===null||u===void 0?void 0:u.edges)||[],y=0,_=b.length;y<_;y++){var x=""+b[y];if(this.updateEdge(x),i){var T=this.edgeProgramIndex[x];if(T===void 0)throw new Error('Sigma: edge "'.concat(x,`" can't be repaint`));this.addEdgeToProgram(x,T)}}i&&b.length>0&&(this.edgeProgram.invalidateBuffers(),this.labelRenderer.labelsDirty=!0),!i&&this.pendingProcess!=="full"&&(this.pendingProcess=b.length>0?"full":"nodes")}return o?this.scheduleRender():this.render(),this}},{key:"scheduleRender",value:function(){var e=this;return this.renderFrame||(this.renderFrame=requestAnimationFrame(function(){e.render()})),this}},{key:"scheduleRefresh",value:function(e){return this.refresh(U(U({},e),{},{schedule:!0}))}},{key:"getViewportZoomedState",value:function(e,r){var i=this.camera.getState(),o=i.ratio,s=i.angle,l=i.x,u=i.y,d=this.internals.settings,c=d.minCameraRatio,h=d.maxCameraRatio;typeof h=="number"&&(r=Math.min(r,h)),typeof c=="number"&&(r=Math.max(r,c));var f=r/o,g={x:this.width/2,y:this.height/2},m=this.viewportToFramedGraph(e),v=this.viewportToFramedGraph(g);return{angle:s,x:(m.x-v.x)*(1-f)+l,y:(m.y-v.y)*(1-f)+u,ratio:r}}},{key:"viewRectangle",value:function(){var e=this.viewportToFramedGraph({x:0,y:0}),r=this.viewportToFramedGraph({x:this.width,y:0}),i=this.viewportToFramedGraph({x:0,y:this.height});return{x1:e.x,y1:e.y,x2:r.x,y2:r.y,height:r.y-i.y}}},{key:"framedGraphToViewport",value:function(e){var r=arguments.length>1&&arguments[1]!==void 0?arguments[1]:{},i=!!r.cameraState||!!r.viewportDimensions||!!r.graphDimensions||!!r.padding,o=r.matrix||(i?Qe(r.cameraState||this.camera.getState(),r.viewportDimensions||this.getDimensions(),r.graphDimensions||this.getGraphDimensions(),r.padding||this.getStagePadding()):this.matrix),s=Rt(o,e);return{x:(1+s.x)*this.width/2,y:(1-s.y)*this.height/2}}},{key:"viewportToFramedGraph",value:function(e){var r=arguments.length>1&&arguments[1]!==void 0?arguments[1]:{},i=!!r.cameraState||!!r.viewportDimensions||!!r.graphDimensions||!!r.padding,o=r.matrix||(i?Qe(r.cameraState||this.camera.getState(),r.viewportDimensions||this.getDimensions(),r.graphDimensions||this.getGraphDimensions(),r.padding||this.getStagePadding(),!0):this.invMatrix),s=Rt(o,{x:e.x/this.width*2-1,y:1-e.y/this.height*2});return isNaN(s.x)&&(s.x=0),isNaN(s.y)&&(s.y=0),s}},{key:"viewportToGraph",value:function(e){var r=arguments.length>1&&arguments[1]!==void 0?arguments[1]:{};return this.normalizationFunction.inverse(this.viewportToFramedGraph(e,r))}},{key:"graphToViewport",value:function(e){var r=arguments.length>1&&arguments[1]!==void 0?arguments[1]:{};return this.framedGraphToViewport(this.normalizationFunction(e),r)}},{key:"graphToFramedGraph",value:function(e){return this.normalizationFunction(e)}},{key:"framedGraphToGraph",value:function(e){return this.normalizationFunction.inverse(e)}},{key:"getGraphToViewportRatio",value:function(){var e={x:0,y:0},r={x:1,y:1},i=Math.sqrt(Math.pow(e.x-r.x,2)+Math.pow(e.y-r.y,2)),o=this.graphToViewport(e),s=this.graphToViewport(r),l=Math.sqrt(Math.pow(o.x-s.x,2)+Math.pow(o.y-s.y,2));return l/i}},{key:"computeNodeExtent",value:function(){var e=this.nodeGraphCoords,r=Object.keys(e);if(!r.length)return{x:[0,1],y:[0,1]};for(var i=1/0,o=-1/0,s=1/0,l=-1/0,u=0,d=r.length;u<d;u++){var c=e[r[u]],h=c.x,f=c.y;h<i&&(i=h),h>o&&(o=h),f<s&&(s=f),f>l&&(l=f)}return{x:[i,o],y:[s,l]}}},{key:"getBBox",value:function(){return this.nodeExtent}},{key:"getCustomBBox",value:function(){return this.customBBox}},{key:"setCustomBBox",value:function(e){return this.customBBox=e,this.scheduleRender(),this}},{key:"kill",value:function(){var e,r,i,o,s;this.emit("kill"),this.removeAllListeners(),this.camera.cancelAnimation(),this.unbindCameraHandlers(),window.removeEventListener("resize",this.activeListeners.handleResize),this.mouseCaptor.kill(),this.touchCaptor.kill(),this.internals.hoverResolver.kill(),this.unbindGraphHandlers(),this.clearIndices(),this.clearState(),this.internals.nodeDataCache={},this.internals.edgeDataCache={},this.renderFrame&&(cancelAnimationFrame(this.renderFrame),this.renderFrame=null);for(var l=this.container;l.firstChild;)l.removeChild(l.firstChild);this.nodeProgram.kill(),this.nodeFramePass.kill(),this.edgeProgram.kill(),this.edgeFramePass.kill(),this.internals.labelProgram.kill(),(e=this.internals.edgeLabelProgram)===null||e===void 0||e.kill(),(r=this.internals.edgeLabelBackgroundProgram)===null||r===void 0||r.kill(),this.internals.backdropProgram.kill(),this.internals.labelBackgroundProgram.kill(),(i=this.internals.attachmentProgram)===null||i===void 0||i.kill(),(o=this.internals.attachmentManager)===null||o===void 0||o.kill(),this.internals.attachmentProgram=null,this.internals.attachmentManager=null;var u=z(this.customLayerPrograms.values()),d;try{for(u.s();!(d=u.n()).done;){var c=d.value.program;c.kill()}}catch(g){u.e(g)}finally{u.f()}if(this.customLayerPrograms.clear(),this.sdfAtlas&&(this.sdfAtlas=null),this.internals.nodeDataTexture&&(this.internals.nodeDataTexture.kill(),this.internals.nodeDataTexture=null),this.internals.nodeFrameTexture&&(this.internals.nodeFrameTexture.kill(),this.internals.nodeFrameTexture=null),this.internals.edgeDataTexture&&(this.internals.edgeDataTexture.kill(),this.internals.edgeDataTexture=null),this.internals.edgeFrameTexture&&(this.internals.edgeFrameTexture.kill(),this.internals.edgeFrameTexture=null),this.webGLContext){var h;(h=this.webGLContext.getExtension("WEBGL_lose_context"))===null||h===void 0||h.loseContext(),this.webGLContext=null}(s=this.gestureHint)===null||s===void 0||s.kill(),this.gestureHint=null,this.mouseLayer.remove();for(var f in this.extraElements)this.extraElements[f].remove();this.extraElements={}}},{key:"scaleSize",value:function(){var e=arguments.length>0&&arguments[0]!==void 0?arguments[0]:1,r=arguments.length>1&&arguments[1]!==void 0?arguments[1]:this.camera.ratio;return e/this.internals.settings.zoomToSizeRatioFunction(r)*(this.getSetting("itemSizesReference")==="positions"?r*this.graphToViewportRatio:1)}},{key:"getStageCanvas",value:function(){return this.stageCanvas}},{key:"getMouseLayer",value:function(){return this.mouseLayer}}])})(rn),Pr=tg;function vt(n){let a=n.trim();return a.length>30?`${a.slice(0,29).trimEnd()}\u2026`:a}function Ls(n){let a=n.map(e=>e.x),t=n.map(e=>e.y);return{left:Math.min(...a),right:Math.max(...a),low:Math.min(...t),high:Math.max(...t)}}function ks(n,a,t,e){let r=[],i=[];for(let o of n){let s=Math.max(o.r,a*1.3/2)+2.5,l={left:o.x-o.r-2.5,right:o.x+o.r+4+o.text.length*a*.56+2.5,low:o.y-s,high:o.y+s};l.left<0||l.right>t||l.low<0||l.high>e||r.some(u=>l.left<u.right&&u.left<l.right&&l.low<u.high&&u.low<l.high)||(r.push(l),i.push(o.n))}return i}function Cs(n,a,t,e,r){let i=[];return n.forEachNode((o,s)=>{s.tag||s.size<t||s.x<a.left||s.x>a.right||s.y<a.low||s.y>a.high||e.has(o)||i.push(o)}),i.length<=r?i:i.sort((o,s)=>n.getNodeAttribute(s,"size")-n.getNodeAttribute(o,"size")||(o<s?-1:1)).slice(0,r)}var ng=240,ag=.9,rg=2.4,ig=.05,og=1,Ps={off:!1,named:!1,mute:!1},Fs={off:!1},Is={hush:!1};function Ns(n,a){let t=new ie({type:n.type,multi:n.multi,allowSelfLoops:n.allowSelfLoops}),e=[];return{top:t,spot:(i,o)=>{t.order&&t.clear(),e=[];let s=(l,u)=>{if(a.has(l)||t.hasNode(l))return;let d=n.getNodeAttributes(l);t.addNode(l,{...d,tag:vt(d.label),pin:u,plate:u}),u&&e.unshift(l)};if(o!==null&&s(o,!0),i!==null){s(i,!0);let l=n.filterNeighbors(i,u=>!a.has(u));l.sort((u,d)=>n.getNodeAttribute(d,"deg")-n.getNodeAttribute(u,"deg")||(u<d?-1:1));for(let u of l)s(u,!1);e.push(...l.filter(u=>!e.includes(u)).slice(0,ng)),n.forEachEdge(i,(u,d,c,h)=>{t.hasNode(c)&&t.hasNode(h)&&t.addEdgeWithKey(u,c,h)})}return t.order},ranked:()=>e}}function Ms(n){let a=[...n].sort((e,r)=>e-r),t=a[Math.floor(a.length*ag)]??a[a.length-1]??0;return Math.min(og,Math.max(ig,t*rg))}function Gs(n,a){let t=new Set,e=new Set;return{gone:t,cut:e,sift:i=>{let o=[],s=[];n.forEachNode((h,f)=>{let g=!i(f);g!==t.has(h)&&(g?(t.add(h),o.push(h)):(t.delete(h),s.push(h)))});let l=o.concat(s);if(!l.length)return l;a.setNodesState(o,{off:!0}),a.setNodesState(s,{off:!1});let u=new Set,d=[],c=[];for(let h of l)n.forEachEdge(h,(f,g,m,v)=>{u.has(f)||(u.add(f),(t.has(m)||t.has(v)?d:c).push(f))});for(let h of d)e.add(h);for(let h of c)e.delete(h);return a.setEdgesState(d,{off:!0}),a.setEdgesState(c,{off:!1}),l}}}var ba=7,zs=4,Fr=13,sg=1.6,lg=.3,ug=.5,Bs=.004,dg=3,cg="Segoe UI Variable Text, Segoe UI, system-ui, sans-serif",hg=`#version 300 es
void main(){gl_Position=vec4(float((gl_VertexID<<1)&2)*2.0-1.0,float(gl_VertexID&2)*2.0-1.0,0.0,1.0);}`,fg=`#version 300 es
precision mediump float;uniform vec4 u_tint;out vec4 o_color;void main(){o_color=u_tint;}`;function mt(n){let a=n.trim().toLowerCase();if(a.startsWith("#")){let s=a.slice(1),l=s.length<=4?[...s].map(d=>d+d).join(""):s,u=d=>parseInt(l.slice(d,d+2),16)/255;return[u(0),u(2),u(4),l.length>=8?u(6):1]}let t=(a.match(/[\d.]+%?/g)??[]).map(s=>s.endsWith("%")?parseFloat(s)/100:parseFloat(s)),[e=0,r=0,i=0,o=1]=t;return[e/255,r/255,i/255,o]}function Us(n){return Math.min(zs,Math.max(0,Math.ceil(Math.log2(1/Math.max(n[3],2**-zs)))))}function Os(n,a,t){return e=>{let r=e.createProgram();for(let[s,l]of[[e.VERTEX_SHADER,hg],[e.FRAGMENT_SHADER,fg]]){let u=e.createShader(s);e.shaderSource(u,l),e.compileShader(u),e.attachShader(r,u),e.deleteShader(u)}e.linkProgram(r);let i=e.getUniformLocation(r,"u_tint"),o=e.createVertexArray();return{render(s){if(t()){e.bindFramebuffer(e.FRAMEBUFFER,null),e.viewport(0,0,s.width*s.pixelRatio,s.height*s.pixelRatio),e.enable(e.BLEND),e.useProgram(r),e.bindVertexArray(o),e.blendFuncSeparate(e.ZERO,e.ONE,e.DST_ALPHA,e.ONE),e.uniform4f(i,0,0,0,1);for(let l=0;l<a;l++)e.drawArrays(e.TRIANGLES,0,3);e.blendFuncSeparate(e.DST_ALPHA,e.ZERO,e.DST_ALPHA,e.ZERO),e.uniform4f(i,n[0]*n[3],n[1]*n[3],n[2]*n[3],n[3]),e.drawArrays(e.TRIANGLES,0,3),e.bindVertexArray(null),e.blendFunc(e.ONE,e.ONE_MINUS_SRC_ALPHA)}},kill(){e.deleteProgram(r),e.deleteVertexArray(o)}}}}function Ir(n){return Math.max(Bs,Math.min(1,n))**ug}function Ws(n){return{labelColor:n.label,labelFont:cg,labelSize:Fr}}function Hs(n){return n===1?{}:{size:{attribute:"bulk",defaultValue:n}}}function $s(n){return{labelRenderedSizeThreshold:ba*n,labelDensity:.35,labelGridCellSize:110,minEdgeThickness:.8,minCameraRatio:Bs,maxCameraRatio:dg,zoomToSizeRatioFunction:Ir}}function gg(n,a=1){let t=[Pt.nodes,{...Ws(n),...Hs(a),label:{attribute:"tag"},cursor:"pointer",depth:"nodes"},{whenState:"named",then:{labelVisibility:"visible"}},{whenState:"mute",then:{labelVisibility:"hidden"}},{whenState:"off",then:{visibility:"hidden"}}],e=[Pt.edges,{color:{attribute:"color",defaultValue:n.edge},size:lg,depth:"edges"},{whenState:"off",then:{visibility:"hidden"}}];return{nodes:t,edges:e}}function pg(n,a=1){let t=[Pt.nodes,{...Ws(n),...Hs(a),label:{attribute:"tag"},backdropColor:n.back,backdropBorderColor:n.backLine,backdropBorderWidth:1,backdropCornerRadius:6,backdropShadowColor:n.shadow,depth:"nodes"},{whenData:"plate",then:{labelVisibility:"visible",backdropVisibility:"visible"}},{whenData:"pin",then:{depth:"pin"}},{whenState:"hush",then:{labelVisibility:"hidden",backdropVisibility:"hidden"}}],e=[Pt.edges,{color:n.edgeOn,size:sg,depth:"edges"}];return{nodes:t,edges:e}}function vg(n,a=1,t=a>1?1:null){return{primitives:{...t===null?{}:{nodes:ir(t)},depthLayers:["edges","nodes","veil"]},customNodeState:{...Ps},customEdgeState:{...Fs},styles:gg(n,a),settings:$s(a)}}function mg(n,a=1,t=a>1?1:null){return{primitives:{...t===null?{}:{nodes:ir(t)},depthLayers:["edges","nodes","pin"]},customNodeState:{...Is},styles:pg(n,a),settings:$s(a)}}function Vs(n,a,t,e=1,r){return new Pr(n,a,vg(t,e,r))}function Nr(n,a,t,e=1,r){return new Pr(n,a,mg(t,e,r))}var Gr=["hole","galaxy","plain"],Mr=(n,a)=>({name:n,look:a,colors:[],accent:"",background:"",size:1,glow:1,motion:1,dust:1,own:!1}),ya={active:"",designs:[Mr("Black hole","hole"),Mr("Galaxy","galaxy"),Mr("Plain","plain")],problem:""},zr=n=>Gr.indexOf(n);function js(n,a){let t=a?"plain":"hole";return n.designs.find(e=>e.name===n.active)??n.designs.find(e=>e.look===t)??ya.designs[0]}function qs(n){let[a,t,e]=mt(n);return .2126*a+.7152*t+.0722*e<.45}function Xs(n){let a=n.background?[`--g-sky:${n.background}`]:[];if(n.accent){let[t,e,r]=mt(n.accent).map(o=>Math.round(o*255)),i={ring:.6,"nebula-a":.3,"nebula-b":.15,"nebula-c":.13};for(let[o,s]of Object.entries(i))a.push(`--g-${o}:rgba(${t}, ${e}, ${r}, ${s})`)}return a.join(";")}function Ks(n,a){let t=new Set(n.designs.map(e=>e.name.toLowerCase()));for(let e=1;;e++){let r=e===1?a:`${a} ${e}`;if(!t.has(r.toLowerCase()))return r}}var bg=12,yg=[["size",.5,2],["glow",0,2],["motion",0,3],["dust",0,3]],xg={accent:{hole:"#f0a04b",galaxy:"#96aaff",plain:"#96aaff"},background:{hole:"#0a0a0b",galaxy:"#12141e",plain:"#12141e"}},xa=n=>n.target.value;function Ys(n,a,t){let e=te.graph.design,r=$("div",{class:"state bad"},n.problem),i=(...g)=>{t.tell("graph",...g).catch(m=>Ee(r,m.message))},o=(g,m)=>{a.own?i("set",a.name,`${g}=${m}`):i("new",Ks(n,e.copy(a.name)),`from=${a.name}`,`${g}=${m}`)},s=a.colors.length?a.colors:Ft,l=g=>o("colors",g.join(",")),u=s.map((g,m)=>$("span",{},$("input",{type:"color",value:g,"aria-label":`${e.colors} ${m+1}`,onchange:v=>l(s.map((p,b)=>b===m?xa(v):p))}),s.length>1?$("button",{type:"button","aria-label":e.remove,title:e.remove,onclick:()=>l(s.filter((v,p)=>p!==m))},"\xD7"):null)),d=(g,m)=>$("div",{class:"row"},m,$("span",{class:"end"},a[g]?$("button",{type:"button",onclick:()=>o(g,"")},e.reset):null,$("input",{type:"color",value:a[g]||xg[g][a.look],"aria-label":m,onchange:v=>o(g,xa(v))}))),c=!1,h=$("button",{type:"button",class:"danger",onclick:()=>{if(c)return i("delete",a.name);c=!0,h.textContent=e.sure}},e.erase),f=g=>{let m=xa(g).trim();m&&m!==a.name&&i("rename",a.name,m)};return $("div",{class:"detail editor"},$("button",{type:"button",class:"back",onclick:t.close},`\u2190 ${te.graph.back}`),$("h3",{},a.name),a.own?null:$("div",{class:"meta"},e.builtIn),r,a.own?$("label",{},e.name,$("input",{type:"text",value:a.name,maxlength:40,spellcheck:"false",onchange:f})):null,$("div",{class:"row"},e.look,En(Gr.map(g=>({value:g,label:e.looks[g]})),a.look,g=>o("look",g))),$("h2",{},e.colors),$("div",{class:"colors"},u,s.length<bg?$("button",{type:"button","aria-label":e.add,title:e.add,onclick:()=>l([...s,Ft[s.length%Ft.length]])},"+"):null,a.colors.length?$("button",{type:"button",onclick:()=>l([])},e.reset):null),a.look==="plain"?null:d("accent",e.accent[a.look]),d("background",e.background),yg.filter(([g])=>a.look!=="plain"||g==="size").map(([g,m,v])=>$("label",{},e.sizes[g],$("input",{type:"range",min:m,max:v,step:.1,value:a[g],onchange:p=>o(g,xa(p))}))),a.own?h:null,$("div",{class:"faint"},e.ask))}var Zs=[33,66,133],_g=9,Tg=3,Sg=30,Eg=4e3,Ag=.012,wg=1.5,Rg=15e3,Dg=1.4,Br=1e3,Lg=.25,Qs=["pointerdown","wheel","touchstart"],kg=()=>window.matchMedia("(prefers-reduced-motion: reduce)").matches;function Cg(n){let a=0,t=0,e=0,r=0,i=()=>{r=performance.now()},o=()=>{if(t+=performance.now()-r,++e<Sg)return;let s=t/e;t=0,e=0,s>_g?a=Math.min(Zs.length-1,a+1):s<Tg&&(a=Math.max(0,a-1))};return n.on("beforeRender",i),n.on("afterRender",o),{gap:()=>Zs[a],stop:()=>{n.off("beforeRender",i),n.off("afterRender",o)}}}var Ur=n=>{let a=()=>ri().then(e=>n(e?.pc.game_mode??!1),()=>n(!1)),t=An(a,Rg);return a(),t};function Js(n,a=Ur){let t=n.live.getCamera(),e=Cg(n.live),r=n.speed??1,i=0,o=0,s=0,l=performance.now(),u=!0,d=!1,c=!1,h=p=>{d=!0,t.setState({angle:t.angle+Ag*r*p}),d=!1,s+=p,!(s<wg)&&(s=0,n.settle())},f=p=>{if(i=requestAnimationFrame(f),p-o<e.gap())return;let b=Math.min(Lg,(p-o)/Br);o=p,rr.phase=p/Br*r*Dg%He,p-l>Eg&&!n.busy()?h(b):n.live.scheduleRender(),n.paint(p/Br*r)},g=()=>{if(!c&&!document.hidden&&!u&&!kg()){i||=requestAnimationFrame(f);return}cancelAnimationFrame(i),i=0},m=()=>{l=performance.now()};for(let p of Qs)n.canvas.addEventListener(p,m,{passive:!0});document.addEventListener("visibilitychange",g);let v=a(p=>{u=p,g()});return{own:()=>d,poke:m,stop:()=>{c=!0,g(),v(),e.stop(),document.removeEventListener("visibilitychange",g);for(let p of Qs)n.canvas.removeEventListener(p,m)}}}function Vt(n){let a=!1;return()=>{a||(a=!0,requestAnimationFrame(()=>{a=!1,n()}))}}function el(n,a){if(typeof requestIdleCallback=="function"){let e=requestIdleCallback(n,{timeout:a});return()=>cancelIdleCallback(e)}let t=setTimeout(n,a);return()=>clearTimeout(t)}var xn=Math.PI*(3-Math.sqrt(5)),jt=6,Pg=4,Fg=12,Ig=3,Ng=.5,Mg=18,Gg=4,tl=.2,zg=3,Bg=8;function Or(n,a){return 2*Math.asin(Math.min(1,n/a))}function Wr(n,a=0){let t=[...n].sort((o,s)=>s.r-o.r),e=a,r=0;!a&&t.length&&(t[0].x=0,t[0].y=0,e=t[0].r,r=1);let i=0;for(;r<t.length;){let o=e+t[r].r,s=[],l=0;for(;r<t.length&&(!s.length||l+Or(t[r].r,o)<=2*Math.PI);)l+=Or(t[r].r,o),s.push(t[r++]);let u=Math.max(0,2*Math.PI-l)/s.length,d=i;for(let c of s){let h=Or(c.r,o)+u;c.x=o*Math.cos(d+h/2),c.y=o*Math.sin(d+h/2),d+=h}e=o+s[0].r,i+=xn}return e}function Ug(n,a,t){let e=new Map;n.forEachNeighbor(a,o=>{let s=t.get(o);s!==void 0&&e.set(s,(e.get(s)??0)+1)});let r=null,i=0;for(let[o,s]of e)(s>i||s===i&&r!==null&&o<r)&&(r=o,i=s);return r}function Og(n,a,t){for(let e of a){if(t.has(e))continue;let r=`\0${e}`,i=[e];t.set(e,r);for(let o=0;o<i.length;o++)n.forEachNeighbor(i[o],s=>{t.has(s)||(t.set(s,r),i.push(s))})}}function Wg(n,a){let t=new Map,e=(r,i)=>{let o=t.get(r)??new Map;o.set(i,(o.get(i)??0)+1),t.set(r,o)};return n.forEachEdge((r,i,o,s)=>{let l=a.get(o),u=a.get(s);l===void 0||u===void 0||l===u||(e(l,u),e(u,l))}),t}function Hg(n){let a=0,t=0,e="";for(let[r,i]of n)a+=i,(i>t||i===t&&r<e)&&(e=r,t=i);return{best:e,most:t,all:a}}function $g(n,a,t){let e=new Map,r=l=>{let u=l;for(let d=e.get(u);d!==void 0;d=e.get(u))u=d;return u},i=(l,u)=>{let d=r(l),c=r(u);d!==c&&e.set(c,d)},o=l=>(t.get(l)??[]).length;for(let[l,u]of Wg(n,a)){for(let[f,g]of u)l<f&&g>=zg&&g>=tl*Math.min(o(l),o(f))&&i(l,f);let{best:d,most:c,all:h}=Hg(u);c*2>h&&c>=tl*o(l)&&i(d,l)}let s=new Map;for(let l of t.keys()){let u=r(l),d=s.get(u);d?d.push(l):s.set(u,[l])}return[...s.values()]}function Vg(n){let a=new Map,t=[],e=[];n.forEachNode((i,o)=>{n.degree(i)?o.cluster?a.set(i,o.cluster):e.push(i):t.push(i)});for(let i=0;i<Gg&&e.length;i++){let o=e.map(s=>[s,Ug(n,s,a)]);e=[];for(let[s,l]of o)l===null?e.push(s):a.set(s,l)}Og(n,e,a);let r=new Map;for(let[i,o]of a){let s=r.get(o);s?s.push(i):r.set(o,[i])}for(let i of r.values())i.sort((o,s)=>n.degree(s)-n.degree(o)||(o<s?-1:1));return{groups:r,loose:t,home:a}}function jg(n,a,t){let e=new Map;for(let[r,i]of t){let o=i[0];for(let s of i){if(s===o)continue;let l=n.degree(s),u=o,d=1/0;n.forEachNeighbor(s,h=>{if(h===o||a.get(h)!==r)return;let f=n.degree(h);f<l||f===l&&h>s||(f<d||f===d&&h<u)&&(u=h,d=f)});let c=e.get(u);c?c.push(s):e.set(u,[s])}}return e}function nl(n,a,t,e){let r=Pg*Math.sqrt(1+Math.sqrt(n.degree(t))),i=[],o=[];for(let c of a.get(t)??[])a.has(c)?o.push(nl(n,a,c,Ig)):i.push(c);let s=Math.sqrt(r*r+i.length*jt*jt),l=s,u=0,d=0;if(o.length){Wr(o,s);let c=[-s,s,-s,s];for(let h of o)c[0]=Math.min(c[0],h.x-h.r),c[1]=Math.max(c[1],h.x+h.r),c[2]=Math.min(c[2],h.y-h.r),c[3]=Math.max(c[3],h.y+h.r);u=(c[0]+c[1])/2,d=(c[2]+c[3])/2,l=Math.hypot(u,d)+s;for(let h of o)l=Math.max(l,Math.hypot(h.x-u,h.y-d)+h.r)}return{node:t,hole:r,leaves:i,heavy:o,r:l+Math.min(e,l*Ng),x:0,y:0,ox:-u,oy:-d}}function al(n,a,t,e){let r=n.getNodeAttributes(a.node);r.x=t+a.ox,r.y=e+a.oy,a.leaves.forEach((i,o)=>{let s=Math.sqrt(a.hole*a.hole+(o+1)*jt*jt),l=n.getNodeAttributes(i);l.x=r.x+s*Math.cos((o+1)*xn),l.y=r.y+s*Math.sin((o+1)*xn)});for(let i of a.heavy)al(n,i,r.x+i.x,r.y+i.y)}function rl(n,a,t,e,r){let i=n.getNodeAttributes(t);i.x+=e,i.y+=r;for(let o of a.get(t)??[])rl(n,a,o,e,r)}function qg(n,a,t,e){n.forEachNode((r,i)=>{if(n.degree(r)<Bg||e.has(r))return;let o=a.get(r),s=0,l=0,u=0,d=0;n.forEachNeighbor(r,(c,h)=>{s++,a.get(c)!==o&&l++,u+=h.x,d+=h.y}),l*2>s&&rl(n,t,r,u/s-i.x,d/s-i.y)})}function Xg(n,a){let t=0;n.forEachNode((r,i)=>{n.degree(r)&&(t=Math.max(t,i.x*i.x+i.y*i.y))});let e=(Math.sqrt(t)+Mg)**2;a.forEach((r,i)=>{let o=Math.sqrt(e+i*jt*jt),s=n.getNodeAttributes(r);s.x=o*Math.cos(i*xn),s.y=o*Math.sin(i*xn)})}function il(n){let{groups:a,loose:t,home:e}=Vg(n),r=jg(n,e,a),i=new Map;for(let[s,l]of a)i.set(s,nl(n,r,l[0],Fg));let o=$g(n,e,a).map(s=>{let l=s.flatMap(u=>i.get(u)??[]);return{list:l,r:l.length>1?Wr(l):l[0].r,x:0,y:0}});Wr(o);for(let s of o)for(let l of s.list)al(n,l,s.x+l.x,s.y+l.y);return qg(n,e,r,new Set([...a.values()].map(s=>s[0]))),Xg(n,t),e}var Kg=110,ol=.5,Yg=1.8,sl=.002,Zg=.009,ll=.3,Qg=1.1,Jg=20261127,ep=1.22,ul=.01,tp=12,np=24,ap=1500,rp=2.2,ip=.01,op=.5,sp=.75,lp=.25,up=4e4;function dp(n){let a=n>>>0;return()=>{a=a+1831565813>>>0;let t=a;return t=Math.imul(t^t>>>15,t|1),t^=t+Math.imul(t^t>>>7,t|61),((t^t>>>14)>>>0)/4294967296}}var dl=n=>(n%1+1)%1;function cl(n,a,t,e=1){let r=n.getContext("2d"),i=dp(Jg),o=Array.from({length:Math.round(Kg*e)},()=>({x:i(),y:i(),r:ol+i()*(Yg-ol),v:sl+i()*(Zg-sl),p:i()*He})),s=0,l=(d,c)=>{let h=a.getBBox(),f=(h.x[0]+h.x[1])/2,g=(h.y[0]+h.y[1])/2,m=Math.max(h.x[1]-h.x[0],h.y[1]-h.y[0])/2*ep,v=a.graphToViewport({x:f,y:g}),p=a.graphToViewport({x:f+m,y:g}),b=Math.hypot(p.x-v.x,p.y-v.y);if(!Number.isFinite(b)||b<1||b>up||!d||!c)return;let y=Math.min(ap,Math.max(np,Math.round(He*b/tp)));r.save(),r.globalAlpha=sp+lp*Math.sin(s*op),r.strokeStyle=t.ring,r.lineWidth=rp,r.lineCap="round",r.setLineDash([ul,He*b/y-ul]),r.lineDashOffset=-(a.getCamera().angle+s*ip)*b,r.beginPath(),r.arc(v.x,v.y,b,0,He),r.stroke(),r.restore()};return{draw:(d=s)=>{s=d;let c=n.clientWidth,h=n.clientHeight;if(!c||!h)return;let f=window.devicePixelRatio||1;(n.width!==Math.round(c*f)||n.height!==Math.round(h*f))&&(n.width=Math.round(c*f),n.height=Math.round(h*f)),r.setTransform(f,0,0,f,0,0),r.clearRect(0,0,c,h),r.fillStyle=t.dust;for(let g of o)r.globalAlpha=ll+(1-ll)*(.5+.5*Math.sin(s*Qg+g.p)),r.beginPath(),r.arc(dl(g.x+Math.sin(g.p)*g.v*s)*c,dl(g.y-g.v*s)*h,g.r,0,He),r.fill();r.globalAlpha=1,l(c,h)}}}var cp=Math.PI*(3-Math.sqrt(5)),_a=14,hp=.55,fp=.75,gp=7.5,pp=.25,vp=2,hl=8,mp=30,bp=20261203,fl=14;function yt(n=bp){let a=n%2147483647;return()=>((a=a*16807%2147483647)-1)/2147483646}function bt(n){return Math.sqrt(-2*Math.log(n()||1e-9))*Math.cos(2*Math.PI*n())}function gl(n,a,t){let e=Math.sqrt(1-a*a);return[n*e*Math.cos(t),n*a*hp,n*e*Math.sin(t)]}function yp(n,a){let t=new Map;for(let i of n)i&&t.set(i,(t.get(i)??0)+1);let e=[...t].sort((i,o)=>o[1]-i[1]||(i[0]<o[0]?-1:1)),r=new Map;return e.forEach(([i,o],s)=>{let l=s<_a,u=l?Math.min(_a,e.length):e.length-_a,d=l?s:s-_a,c=l?23+a()*9:28+Math.pow(a(),.8)*24;r.set(i,[...gl(c,1-2*(d+.5)/u,d*cp),Math.min(gp,fp*Math.cbrt(o))])}),r}function xp(n,a){let t=yp(n,a),e=new Float32Array(n.length*3);return n.forEach((r,i)=>{let o=t.get(r);o?e.set([o[0]+bt(a)*o[3],o[1]+bt(a)*o[3]*.7,o[2]+bt(a)*o[3]],i*3):e.set(gl(15+Math.pow(a(),.8)*42,a()*2-1,a()*Math.PI*2),i*3)}),e}function _p(n,a,t){let e=new Float32Array(n.length),r=new Int32Array(a.length),i=(o,s)=>{for(let l=0;l<3;l++)e[s*3+l]+=n[o*3+l];r[s]++};for(let[o,s]of t)a[o]===a[s]&&(i(o,s),i(s,o));for(let o=0;o<n.length;o++){let s=r[Math.floor(o/3)];s&&(n[o]+=(e[o]/s-n[o])*pp)}}function Tp(n,a){for(let t=0;t<n.length;t+=3){let e=Math.hypot(n[t],n[t+1],n[t+2]);if(e>=fl)continue;let r=fl+.01+a()*5;if(e<.001)n[t]=r;else for(let i=0;i<3;i++)n[t+i]*=r/e}}function pl(n,a){let t=yt(),e=xp(n,t);for(let r=0;r<vp;r++)_p(e,n,a);return Tp(e,t),e}function vl(n,a){let t=yt(5),e=(o,s)=>Math.hypot(n[o*3]-n[s*3],n[o*3+1]-n[s*3+1],n[o*3+2]-n[s*3+2]),r=new Set,i=[];for(let o of a){let s=[];for(let l of a){if(o===l)continue;let u=e(o,l);u<=hl&&s.push([u,l])}s.sort((l,u)=>l[0]-u[0]);for(let[l,u]of s.slice(0,t()<.3?3:2)){let d=o<u?`${o} ${u}`:`${u} ${o}`;r.has(d)||(r.add(d),i.push([o,u,.19*(1-l/hl)+.04]))}}for(let o=0;o<mp&&a.length;o++){let s=a[Math.floor(t()*a.length)],l=a[Math.floor(t()*a.length)],u=e(s,l);u>=10&&u<=26&&i.push([s,l,.06])}return i}function ml(n,a,t,e,r,i){let[o,s,l,u]=[Math.sin(n),Math.cos(n),Math.sin(a),Math.cos(a)],d=Math.tan(r*Math.PI/360);return{pos:[e[0]+t*u*o,e[1]+t*l,e[2]+t*u*s],right:[s,0,-o],up:[-l*o,u,-l*s],fwd:[-u*o,-l,-u*s],lens:[d*i,d]}}function _n(n,a,t,e,r){let i=a[t*3]-n.pos[0],o=a[t*3+1]-n.pos[1],s=a[t*3+2]-n.pos[2],l=i*n.fwd[0]+o*n.fwd[1]+s*n.fwd[2];if(l<.1)return null;let u=(i*n.right[0]+o*n.right[1]+s*n.right[2])/(l*n.lens[0]),d=(i*n.up[0]+o*n.up[1]+s*n.up[2])/(l*n.lens[1]);return[(u+1)/2*e,(1-d)/2*r,l]}var Sp=45,bl=66,Ep=720,Ap=99,wp=14,Rp=160,Dp=34,Lp=.215,yl=1.5,kp=.0367,Cp=.6,Pp=.06,Fp=60,Ip=513e-6,xl=1.4,Np=n=>n<.5?4*n*n*n:1-Math.pow(2-2*n,3)/2;function _l(n,a){let t=()=>n()&&n()<Ep?Ap:bl,e=0,r=Lp,i=bl,o=[0,0,0],s=[0,0],l=null,u=!0,d=h=>{e+=s[0]*h,r=Math.min(yl,Math.max(-yl,r+s[1]*h)),s=s.map(f=>f*(1-h))},c=h=>{if(!l)return;l.t=Math.min(1,l.t+h/xl);let f=Np(l.t),[g,m,v,p]=l.from.map((b,y)=>b+(l.to[y]-b)*f);o=[g,m,v],i=p,l.t>=1&&(l=null)};return{pose:h=>ml(e,r,i,o,Sp,h),turn:(h,f)=>{let g=Math.PI*2*Cp/(a()||1);s=[s[0]-h*g,s[1]+f*g]},zoom:h=>{u=!1,l=null,i=Math.min(Rp,Math.max(wp,i*Math.exp(h*Ip)))},fly:h=>{u=h===null,l={t:0,from:[...o,i],to:h?[...h,Dp]:[0,0,0,t()]}},fit:()=>{u&&!l&&(i=t())},step:(h,f)=>{e-=kp*f*h,d(1-Math.pow(1-Pp,h*Fp)),c(h)},jump:()=>{d(1),c(xl)}}}var Mp=4;function Tl(n,a){let t=null,e=null,r=!1,i=Vt(()=>{!r&&e&&a.hover(e)}),o=[["pointerdown",l=>{l.button===0&&(t={x:l.clientX,y:l.clientY,dragged:!1},n.setPointerCapture(l.pointerId))}],["pointermove",l=>{if(!t){e=l,i();return}let u=l.clientX-t.x,d=l.clientY-t.y;!t.dragged&&Math.hypot(u,d)<Mp||(t={x:l.clientX,y:l.clientY,dragged:!0},a.turn(u,d))}],["pointerup",l=>{let u=t;t=null,u&&!u.dragged&&a.click(l)}],["pointercancel",()=>{t=null}],["pointerleave",()=>{e=null,t||a.hover(null)}],["dblclick",l=>a.open(l)]],s=l=>{l.preventDefault(),a.zoom(l.deltaY)};for(let[l,u]of o)n.addEventListener(l,u);return n.addEventListener("wheel",s,{passive:!1}),{held:()=>t!==null,stop:()=>{r=!0;for(let[l,u]of o)n.removeEventListener(l,u);n.removeEventListener("wheel",s)}}}var Gp=16,zp=7,Bp=14,Up=[0,-5.2,0];function Sl(n,a,t,e,r){let i=document.createElement("button");i.className=a;let o=document.createElement("b");if(o.textContent=t,i.append(o),e){let s=document.createElement("small");s.textContent=e,i.append(s)}return i.addEventListener("click",r),n.append(i),i}function El(n,a,t,e,r){let i=e.map(l=>({el:Sl(n,"area",l.name,te.graph.stars(l.count),()=>r(l.hub)),at:new Float32Array(l.at)}));i.push({el:Sl(n,"home",te.graph.home,"",()=>r(null)),at:new Float32Array(Up)});let o=new Map,s=(l,u)=>{let d=o.get(l);return d||(d=document.createElement("span"),d.textContent=u,o.set(l,d),n.append(d)),d};return(l,u,d,c,h)=>{for(let m of i){let v=_n(l,m.at,0,u,d),p=v!==null&&v[0]>0&&v[0]<u&&v[1]>0&&v[1]<d;m.el.hidden=!p,v&&(m.el.style.transform=`translate(${v[0]}px, ${v[1]}px) translate(-50%, -50%)`)}let f=[],g=new Set;c.forEach((m,v)=>{if(g.has(m))return;let p=_n(l,a,m,u,d);if(!p||p[0]<0||p[0]>u||p[1]<0||p[1]>d)return;let b=vt(t(m)),y=b.length*zp+Bp;v>=h&&f.some(([_,x,T])=>Math.abs(x-p[1])<Gp&&p[0]<_+T&&_<p[0]+y)||(f.push([p[0],p[1],y]),g.add(m),s(m,b).style.transform=`translate(${Math.round(p[0]+9)}px, ${Math.round(p[1]-8)}px)`)});for(let[m,v]of o)g.has(m)||(v.remove(),o.delete(m))}}var Op=`
attribute vec2 at;
varying vec2 vUv;
void main(){ vUv = at * 0.5 + 0.5; gl_Position = vec4(at, 0.0, 1.0); }
`,Wp=`
precision highp float;
varying vec2 vUv;
uniform float uTime;
uniform vec3 uPos, uRight, uUp, uFwd;
uniform vec2 uLens;
uniform float uGlow;
uniform vec3 uSky, uMistA, uMistB, uOuter, uDisk, uHot, uHaze, uRing;

const float RS = 1.0;
const float DISK_IN = 2.3;
const float DISK_OUT = 10.0;
const float BOUND = 17.0;

float hash(vec3 p){
  p = fract(p * 0.3183099 + vec3(0.1, 0.2, 0.3));
  p *= 17.0;
  return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}
float noise(vec3 x){
  vec3 i = floor(x), f = fract(x);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(hash(i), hash(i + vec3(1,0,0)), f.x),
                 mix(hash(i + vec3(0,1,0)), hash(i + vec3(1,1,0)), f.x), f.y),
             mix(mix(hash(i + vec3(0,0,1)), hash(i + vec3(1,0,1)), f.x),
                 mix(hash(i + vec3(0,1,1)), hash(i + vec3(1,1,1)), f.x), f.y), f.z);
}
float fbm(vec3 p){
  float v = 0.0, a = 0.5;
  for (int i = 0; i < 5; i++){ v += a * noise(p); p = p * 2.03 + vec3(1.7, 9.2, 3.1); a *= 0.5; }
  return v;
}
vec3 background(vec3 d){
  vec3 q = d * 2.0 + vec3(0.0, 0.0, uTime * 0.003);
  float n = fbm(q + fbm(q * 1.6 + 4.0) * 0.9);
  float neb = smoothstep(0.38, 0.9, n);
  vec3 col = uSky;
  col += neb * neb * uMistA;
  col += pow(neb, 3.0) * uMistB;
  vec3 sp = d * 380.0;
  float hs = hash(floor(sp));
  if (hs > 0.988) col += smoothstep(0.32, 0.0, length(fract(sp) - 0.5)) * (hs - 0.988) / 0.012 * 0.55;
  return col;
}
vec4 disk(vec3 p, vec3 rd){
  float r = length(p.xz);
  if (r < DISK_IN || r > DISK_OUT) return vec4(0.0);
  float x = (r - DISK_IN) / (DISK_OUT - DISK_IN);
  float phi = atan(p.z, p.x);
  float a1 = phi + uTime * 0.32;
  float a2 = phi + uTime * 0.12;
  vec3 q1 = vec3(cos(a1) * r * 0.9, sin(a1) * r * 0.9, r * 1.6);
  vec3 q2 = vec3(cos(a2) * r * 1.1, sin(a2) * r * 1.1, r * 2.2 + 7.0);
  float n1 = fbm(q1 * 1.4 + fbm(q1 * 2.2) * 1.3);
  float n2 = fbm(q2 * 1.2 + fbm(q2 * 1.8 + 3.0) * 1.4);
  float n = mix(n1, n2, smoothstep(0.1, 0.7, x));
  float radial = smoothstep(0.0, 0.05, x) * pow(1.0 - x, 1.4);
  float dens = radial * (0.25 + 1.5 * n * n);
  vec3 tang = normalize(vec3(-p.z, 0.0, p.x));
  float v = sqrt(0.5 / r) * 0.9;
  float D = 1.0 / (inversesqrt(1.0 - v * v) * (1.0 - v * dot(tang, -rd)));
  float heat = pow(DISK_IN / r, 1.3);
  vec3 c = mix(uOuter, uDisk, smoothstep(0.0, 0.5, heat));
  c = mix(c, uHot, smoothstep(0.45, 1.0, heat * (0.7 + 0.6 * n)));
  c *= (0.6 + 2.6 * heat) * D * D * D * (0.5 + n);
  return vec4(c, clamp(dens * 1.1, 0.0, 0.96));
}
vec3 aces(vec3 x){
  return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}
void main(){
  vec2 ndc = vUv * 2.0 - 1.0;
  vec3 rd = normalize(uFwd + uRight * ndc.x * uLens.x + uUp * ndc.y * uLens.y);
  vec3 ro = uPos;
  vec3 col;
  float b = dot(ro, rd);
  float c = dot(ro, ro) - BOUND * BOUND;
  float disc = b * b - c;
  if (disc < 0.0 || (c > 0.0 && -b < 0.0)){
    col = background(rd);
  } else {
    vec3 p = ro + rd * max(-b - sqrt(max(disc, 0.0)), 0.0);
    vec3 v = rd;
    vec3 hv = cross(p, v);
    float h2 = dot(hv, hv);
    vec3 acc = vec3(0.0);
    float alpha = 0.0, glow = 0.0, ring = 0.0;
    bool absorbed = false;
    for (int i = 0; i < 220; i++){
      float r = length(p);
      float dt = clamp(0.055 * r, 0.025, 0.7);
      vec3 prev = p;
      v += -1.5 * h2 * p / pow(r, 5.0) * dt;
      p += v * dt;
      if (prev.y * p.y < 0.0){
        vec4 d = disk(mix(prev, p, prev.y / (prev.y - p.y)), normalize(v));
        acc += (1.0 - alpha) * d.rgb * d.a;
        alpha += (1.0 - alpha) * d.a;
      }
      float rr = length(p);
      float rxz = length(p.xz);
      glow += (1.0 - alpha) * exp(-abs(p.y) * 2.2) * smoothstep(DISK_OUT + 4.0, DISK_IN, rxz) * smoothstep(1.8, DISK_IN + 0.4, rxz) * dt * 0.03;
      ring += (1.0 - alpha) * exp(-pow(abs(rr - 1.55) * 6.0, 2.0)) * dt * 0.05;
      if (rr < RS){ absorbed = true; break; }
      if (rr > BOUND && dot(p, v) > 0.0) break;
      if (alpha > 0.985) break;
    }
    vec3 bg = absorbed ? vec3(0.0) : background(normalize(v));
    if (absorbed){ glow *= 0.35; ring = 0.0; }
    col = acc + (1.0 - alpha) * bg + uGlow * (glow * uHaze + ring * uRing);
  }
  col = aces(col * 1.15);
  col *= mix(0.55, 1.0, smoothstep(1.55, 0.35, length(ndc * vec2(0.85, 1.0))));
  gl_FragColor = vec4(pow(col, vec3(0.4545)), 1.0);
}
`;function Ta(n,a,t){let e=n.createProgram();if(!e)return null;for(let[r,i]of[[n.VERTEX_SHADER,a],[n.FRAGMENT_SHADER,t]]){let o=n.createShader(r);if(!o)return null;n.shaderSource(o,i),n.compileShader(o),n.attachShader(e,o)}return n.linkProgram(e),n.getProgramParameter(e,n.LINK_STATUS)?e:null}var Hp={uSky:[.01,.01,.011],uMistA:[.085,.083,.078],uMistB:[.025,.03,.018],uOuter:[.45,.24,.1],uDisk:[.95,.56,.24],uHot:[1,.94,.84],uHaze:[1,.7,.4],uRing:[1,.85,.65]},$p=8;function Vp(n){let a=n**2.2,[t,e]=[0,$p];for(let r=0;r<30;r++){let i=(t+e)/2,o=i*1.15;o*(2.51*o+.03)/(o*(2.43*o+.59)+.14)<a?t=i:e=i}return t}function Al(n,a){let t={...Hp},e=s=>[1,3,5].map(l=>parseInt(s.slice(l,l+2),16)/255);if(a&&(t.uSky=e(a).map(Vp)),!n)return t;let r=e(n).map(s=>s**2.2),i=s=>r.map(l=>l+(1-l)*s),o=s=>r.map(l=>l*s);return{...t,uMistA:o(.09),uMistB:o(.03),uOuter:o(.45),uDisk:i(.08),uHot:i(.8),uHaze:i(.2),uRing:i(.55)}}function wl(n,a,t){let e=Ta(n,Op,Wp);if(!e)return null;let r=n.createBuffer();n.bindBuffer(n.ARRAY_BUFFER,r),n.bufferData(n.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),n.STATIC_DRAW);let i=n.getAttribLocation(e,"at"),[o,s,l,u,d,c]=["uTime","uPos","uRight","uUp","uFwd","uLens"].map(h=>n.getUniformLocation(e,h));n.useProgram(e),n.uniform1f(n.getUniformLocation(e,"uGlow"),t);for(let[h,f]of Object.entries(a))n.uniform3fv(n.getUniformLocation(e,h),f);return(h,f)=>{n.useProgram(e),n.bindBuffer(n.ARRAY_BUFFER,r),n.enableVertexAttribArray(i),n.vertexAttribPointer(i,2,n.FLOAT,!1,0,0),n.uniform1f(o,h),n.uniform3fv(s,f.pos),n.uniform3fv(l,f.right),n.uniform3fv(u,f.up),n.uniform3fv(d,f.fwd),n.uniform2fv(c,f.lens),n.drawArrays(n.TRIANGLES,0,3)}}var Rl=`
attribute vec3 aPos, aColor;
attribute float aSize, aPhase, aShow, aHub, aOrbit;
uniform float uTime, uScale;
uniform vec3 uPos, uRight, uUp, uFwd;
uniform vec2 uLens;
varying float vA, vHub;
varying vec3 vColor;
void main(){
  vec3 wp = aPos;
  if (aOrbit > 0.5){
    float ang = aPos.z + uTime * 0.55 * pow(10.5 / aPos.x, 1.5);
    wp = vec3(cos(ang) * aPos.x, aPos.y, sin(ang) * aPos.x);
  }
  vec3 v = wp - uPos;
  float depth = dot(v, uFwd);
  gl_Position = vec4(dot(v, uRight) / uLens.x, dot(v, uUp) / uLens.y, 0.0, depth);
  gl_PointSize = aSize * uScale / max(depth, 0.1);
  float L = length(v);
  vec3 d = v / L;
  float tc = dot(-uPos, d);
  float seen = 1.0;
  if (tc > 0.0 && tc < L) seen = smoothstep(2.4, 4.5, length(uPos + d * tc));
  vA = aShow * seen * (0.7 + 0.3 * sin(uTime * (0.6 + aPhase * 1.8) + aPhase * 40.0));
  vHub = aHub;
  vColor = aColor;
}
`,Dl=`
precision highp float;
uniform float uGlow;
varying float vA, vHub;
varying vec3 vColor;
void main(){
  vec2 uv = gl_PointCoord * 2.0 - 1.0;
  float d = length(uv);
  float core = exp(-d * d * 22.0);
  float halo = exp(-d * d * 5.0) * 0.16 * uGlow;
  float spikes = vHub * (exp(-abs(uv.x) * 45.0) + exp(-abs(uv.y) * 45.0)) * max(1.0 - d, 0.0) * 0.8;
  float a = (core + halo + spikes) * vA;
  if (a < 0.004) discard;
  gl_FragColor = vec4(vColor, a);
}
`,Ll=`
attribute vec3 aPos;
attribute vec4 aTint;
attribute float aU;
uniform float uHead, uLen, uDim;
uniform vec3 uPos, uRight, uUp, uFwd;
uniform vec2 uLens;
varying vec4 vTint;
void main(){
  vec3 v = aPos - uPos;
  gl_Position = vec4(dot(v, uRight) / uLens.x, dot(v, uUp) / uLens.y, 0.0, dot(v, uFwd));
  float L = length(v);
  vec3 d = v / L;
  float tc = dot(-uPos, d);
  float a = aTint.a * uDim;
  if (tc > 0.0 && tc < L) a *= smoothstep(2.4, 4.5, length(uPos + d * tc));
  if (uLen > 0.0){
    float behind = fract(uHead - aU);
    a *= behind < uLen ? pow(1.0 - behind / uLen, 2.4) : 0.0;
  }
  vTint = vec4(aTint.rgb, a);
}
`,kl=`
precision mediump float;
varying vec4 vTint;
void main(){ gl_FragColor = vTint; }
`;var jp=2600,qp=6,Sa=420,Cl=["uPos","uRight","uUp","uFwd","uLens"],Hr=[["aPos",3],["aColor",3],["aSize",1],["aPhase",1],["aShow",1],["aHub",1],["aOrbit",1]],$r=[["aPos",3],["aTint",4],["aU",1]],Ve=11,Il=8;function qt(n,a,t){let e=n.createBuffer(),r=t.reduce((s,[,l])=>s+l,0),i=t.map(([s,l])=>[n.getAttribLocation(a,s),l]),o=0;return{fill:s=>{o=s.length/r,n.bindBuffer(n.ARRAY_BUFFER,e),n.bufferData(n.ARRAY_BUFFER,s,n.DYNAMIC_DRAW)},draw:s=>{if(!o)return;n.bindBuffer(n.ARRAY_BUFFER,e);let l=0;for(let[u,d]of i)n.enableVertexAttribArray(u),n.vertexAttribPointer(u,d,n.FLOAT,!1,r*4,l*4),l+=d;n.drawArrays(s,0,o)}}}function Xp(n){let a=yt(7),t=Math.round(jp*n),e=new Float32Array(t*Ve);for(let r=0;r<t;r++){let i=10.5+Math.pow(a(),1.4)*10,o=bt(a)*.6*(i/10.5);e.set([i,o,a()*Math.PI*2,1,.97,.93,.18+a()*.32,a(),.2+a()*.45,0,1],r*Ve)}return e}var Vr=n=>n.map(a=>a/(Math.hypot(...n)||1)),Pl=(n,a)=>[n[1]*a[2]-n[2]*a[1],n[2]*a[0]-n[0]*a[2],n[0]*a[1]-n[1]*a[0]],Nl=(n,a)=>[0,1,2].map(t=>(n.e1[t]*Math.cos(a)+n.e2[t]*Math.sin(a))*n.radius);function Kp(){let n=yt(11);return Array.from({length:qp},()=>{let a=34+n()*20,t=Vr([bt(n),.4+n()*.6,bt(n)+1.2]),e=Vr(Pl([1,0,0],t)),r=Vr(Pl(t,e)),i={line:new Float32Array((Sa+1)*8),head:n(),length:.22+n()*.16,speed:(.006+n()*.01)*(n()<.5?1:-1),radius:a,e1:e,e2:r};for(let o=0;o<=Sa;o++)i.line.set([...Nl(i,o/Sa*Math.PI*2),1,.98,.95,.9,o/Sa],o*8);return i})}function Fl(n,a,t){n.uniform3fv(a.uPos,t.pos),n.uniform3fv(a.uRight,t.right),n.uniform3fv(a.uUp,t.up),n.uniform3fv(a.uFwd,t.fwd),n.uniform2fv(a.uLens,t.lens)}function Ml(n,a){let t=n.getContext("webgl",{alpha:!1,antialias:!0,depth:!1,powerPreference:"high-performance",failIfMajorPerformanceCaveat:!0}),e=t&&Ta(t,Rl,Dl),r=t&&Ta(t,Ll,kl),i=t&&wl(t,Al(a.accent,a.background),a.glow);if(!t||!e||!r||!i)return null;let o=(v,p)=>Object.fromEntries(p.map(b=>[b,t.getUniformLocation(v,b)])),s=o(e,[...Cl,"uTime","uScale","uGlow"]),l=o(r,[...Cl,"uHead","uLen","uDim"]),u=qt(t,e,Hr),d=qt(t,e,Hr),c=qt(t,e,Hr),h=qt(t,r,$r),f=qt(t,r,$r),g=Kp().map(v=>{let p=qt(t,r,$r);return p.fill(v.line),{...v,drawn:p}});d.fill(Xp(a.dust));let m=(v,p,b)=>{t.useProgram(r),Fl(t,l,v),t.uniform1f(l.uLen,0),t.uniform1f(l.uDim,b?.25:1),h.draw(t.LINES),t.uniform1f(l.uDim,1),f.draw(t.LINES);let y=new Float32Array(g.length*Ve);g.forEach((_,x)=>{let T=((_.head+p*_.speed)%1+1)%1;t.uniform1f(l.uHead,T),t.uniform1f(l.uLen,_.length),_.drawn.draw(t.LINE_STRIP),y.set([...Nl(_,T*Math.PI*2),1,.97,.93,2.4,.5,1,0,0],x*Ve)}),c.fill(y)};return{stars:u.fill,links:h.fill,lit:f.fill,draw:(v,p,b,y,_)=>{(n.width!==b||n.height!==y)&&(n.width=b,n.height=y),t.viewport(0,0,b,y),t.disable(t.BLEND),i(p,v),t.enable(t.BLEND),t.blendFunc(t.SRC_ALPHA,t.ONE),m(v,p,_),t.useProgram(e),Fl(t,s,v),t.uniform1f(s.uTime,p),t.uniform1f(s.uGlow,a.glow);let x=y/(2*v.lens[1]);t.uniform1f(s.uScale,x),d.draw(t.POINTS),t.uniform1f(s.uScale,x*a.size),u.draw(t.POINTS),t.uniform1f(s.uScale,x),c.draw(t.POINTS)},stop:()=>t.getExtension("WEBGL_lose_context")?.loseContext()}}var Yp=1700,Zp=24,Qp=24,Jp=.12,ev=9,tv=4,nv=3,Ea=[1,.97,.93],av=.25,Gl=[.92,.92,.95],zl=.03,rv=12,iv=.4,ov=.7,sv=30,lv=120,Bl=(n,a,t)=>Math.max(t,Math.min(1,Math.sqrt(a/n)));function uv(n){let a=parseInt(n.slice(1,7),16);return Number.isNaN(a)?Ea:[(a>>16)/255,(a>>8&255)/255,(a&255)/255]}function dv(n,a){let t=new Set;return n.filter(e=>a[e]!==""&&!t.has(a[e])&&t.add(a[e]))}function Ul(n,a,t=!1){let e=n.nodes(),r=new Map(e.map((R,E)=>[R,E])),i=e.map(R=>n.getNodeAttributes(R)),o=n.mapEdges((R,E,C,L)=>[r.get(C),r.get(L)]),s=e.map(R=>a.get(R)??""),l=pl(s,o),u=i.map(R=>uv(R.color)),d=u.map(R=>t?R.map((E,C)=>E+(Ea[C]-E)*av):Ea),c=(R,E)=>i[E].deg-i[R].deg,h=[...e.keys()].sort(c),f=new Set(h.slice(0,Yp)),g=new Set(dv(h,s).slice(0,Zp)),m=vl(l,[...f]),v=yt(3),p=new Float32Array(e.length*Ve),b=new Float32Array(e.length);e.forEach((R,E)=>{let C=g.has(E)?2.2+v()*1.2:f.has(E)?.32+Math.pow(v(),3)*.9:.24+v()*.2;b[E]=g.has(E)?1:f.has(E)?.3+v()*.55:.3+v()*.25,p.set([l[E*3],l[E*3+1],l[E*3+2],...Ea,C,v(),b[E],g.has(E)?1:0,0],E*Ve)});let y=new Uint8Array(e.length),_=null,x=null,T=null,w=[],S=0,D=(R,E,C,L,I)=>{if(!(y[E]||y[C]))for(let M of[E,C])R.push(l[M*3],l[M*3+1],l[M*3+2],...L,I,0)},k=R=>n.neighbors(e[R]).map(E=>r.get(E));return{keys:e,at:l,label:R=>i[R].label,find:R=>R===null?null:r.get(R)??null,middle:R=>{let E=[0,0,0],C=0;return i.forEach((L,I)=>{if(L.cluster===R){for(let M=0;M<3;M++)E[M]+=l[I*3+M];C++}}),E.map(L=>L/(C||1))},focused:()=>_,hovered:()=>x,dimmed:()=>T!==null,shown:()=>[e.length-y.reduce((R,E)=>R+E,0),o.length-S],sift:R=>{let E=!1;return i.forEach((C,L)=>{let I=R(C)?0:1;y[L]!==I&&(y[L]=I,E=!0)}),E},light:(R,E)=>{_=R===null?null:r.get(R)??null,x=E===null?null:r.get(E)??null;let C=_??x,L=C===null?[]:k(C);T=C===null?null:new Set([C,x??C,...L]),w=L.sort(c).slice(0,Qp)},stars:()=>{for(let R=0;R<e.length;R++){let E=T?.has(R)??!1,C=y[R]?0:T?E?g.has(R)?1:Bl(T.size,lv,.35):b[R]*Jp:b[R];p.set(E?u[R]:d[R],R*Ve+nv),p[R*Ve+Il]=C}return p},links:()=>{let R=[];for(let[E,C,L]of m)D(R,E,C,Gl,L);S=0;for(let[E,C]of o)if(y[E]||y[C])S++;else{let L=Math.min(1,rv/Math.max(i[E].deg,i[C].deg,1));D(R,E,C,Gl,(s[E]===s[C]?zl:zl*iv)*L)}return new Float32Array(R)},lit:()=>{let R=[],E=_??x;if(E===null)return new Float32Array(R);let C=k(E),L=ov*Bl(C.length,sv,.1);for(let I of C)D(R,E,I,u[I],L);return new Float32Array(R)},wanted:()=>{let R=[x,_].filter(E=>E!==null);return[[...R,...w].filter(E=>!y[E]),R.length]},under:(R,E,C,L,I)=>{let M=null,N=ev;for(let F=0;F<e.length;F++){if(y[F])continue;let P=_n(R,l,F,L,I);if(!P)continue;let G=Math.hypot(P[0]-E,P[1]-C)-(g.has(F)?tv:0);G>=N||(N=G,M=F)}return M}}}var cv=6,hv=1.5,fv=.05;function gv(n,a,t){let e=t===0||window.matchMedia("(prefers-reduced-motion: reduce)").matches,r=0,i=0,o=!0,s=!1,l=h=>{r=requestAnimationFrame(l);let f=Math.min(fv,(h-i)/1e3);i=h,n(f)},u=()=>{if(!s&&!document.hidden&&!o&&!e){if(r)return;i=performance.now(),r=requestAnimationFrame(l);return}cancelAnimationFrame(r),r=0},d=Vt(()=>{!s&&!r&&a()});document.addEventListener("visibilitychange",u);let c=Ur(h=>{o=h,u(),d()});return{running:()=>r!==0,queue:d,stop:()=>{s=!0,u(),c(),document.removeEventListener("visibilitychange",u)}}}function Ol(n,a,t,e,r,i,o){let s=Ml(n,i);if(!s)return null;let l=Ul(t,e,i.colors.length>0),u=_l(()=>n.clientWidth,()=>n.clientHeight),d=r.slice(0,cv).map(S=>({name:S.name,count:S.count,hub:S.hub,at:l.middle(S.key)})),c=El(a,l.at,l.label,d,S=>o.click(S)),h=0,f=u.pose(1),g=!1,m=()=>{let S=n.clientWidth,D=n.clientHeight;if(!S||!D)return;let k=Math.min(window.devicePixelRatio||1,hv);f=u.pose(S/D),s.draw(f,h,Math.round(S*k),Math.round(D*k),l.dimmed()),c(f,S,D,...l.wanted())},v=gv(S=>{h+=S*i.motion,u.step(S,!y.held()&&l.hovered()===null?i.motion:0),m()},m,i.motion),p=()=>{v.running()||(u.jump(),v.queue())},b=S=>{let D=n.getBoundingClientRect();return l.under(f,S.clientX-D.left,S.clientY-D.top,D.width,D.height)},y=Tl(n,{hover:S=>{let D=S?b(S):null;D!==l.hovered()&&(n.style.cursor=D===null?"":"pointer",o.hover(D===null?null:l.keys[D]))},turn:(S,D)=>{u.turn(S,D),p()},zoom:S=>{u.zoom(S),p()},click:S=>{let D=b(S);D===null&&l.focused()===null||o.click(D===null||D===l.focused()?null:l.keys[D])},open:S=>{let D=b(S);D!==null&&o.open(l.keys[D])}}),_=()=>{s.links(l.links()),s.stars(l.stars()),s.lit(l.lit())},x=()=>{w(),o.lost()};n.addEventListener("webglcontextlost",x);let T=new ResizeObserver(()=>{u.fit(),p()});T.observe(n);function w(){g||(g=!0,v.stop(),y.stop(),T.disconnect(),n.removeEventListener("webglcontextlost",x),s?.stop())}return _(),{sift:S=>l.sift(S)?(_(),v.queue(),!0):!1,counts:l.shown,light:(S,D)=>{l.light(S,D),s.stars(l.stars()),s.lit(l.lit()),v.queue()},center:S=>{let D=l.find(S);u.fly(D===null?null:[l.at[D*3],l.at[D*3+1],l.at[D*3+2]]),p()},stop:w}}function jr(n,a){return Math.max(1,Math.ceil((a-n)/3600))}function Wl(n,a,t){let e=Math.floor(n/3600)*3600;return t>=jr(n,a)?a:Math.min(a,e+Math.max(1,t)*3600)}function Hl(n,a){let t=new Date(n*1e3),e=t.toLocaleDateString("en-US",{year:"numeric",month:"short",day:"numeric",timeZone:a}),r=t.toLocaleTimeString("en-GB",{hour:"2-digit",minute:"2-digit",timeZone:a});return`${e}, ${r}`}var pv=10,vv=14,mv=200,bv=2e3,yv=120,xv=160,$l=140,_v=400,Vl=12,Tv=.4,Sv=24,Ev=350,jl=640,Av=4e3,wv=.4,ql=new WeakMap;function Rv(n,a){let t=ql.get(n);if(t)return a.forEachNode(r=>a.mergeNodeAttributes(r,t.at.get(r)??{})),t.home;let e=il(a);return ql.set(n,{home:e,at:new Map(a.mapNodes((r,i)=>[r,{x:i.x,y:i.y}]))}),e}async function Yb(n,a){Ee(n,$("div",{class:"empty",style:"margin:24px"},te.graph.loading));let t=()=>Ca("looks"),[e,r]=await Promise.all([Ca("graph",...a?[a]:[]),t().catch(()=>ya)]),i=r,o=Kn.plain?"plain":null,s=!1,l=!1,u=()=>{},d=$("div",{class:"design"}),c=()=>document.documentElement.dataset.theme==="light",h=()=>js(i,c()),f=()=>o&&zr(o)>zr(h().look)?o:h().look,g=()=>JSON.stringify([h(),f()]),m="",v=()=>{d.querySelector(".pick.open")||Ee(d,En(i.designs.map(w=>({value:w.name,label:w.name,hint:w.own?te.graph.design.own:void 0})),h().name,w=>{_("graph","use",w).catch(x)}),i===ya?null:$("button",{type:"button",onclick:()=>b()},te.graph.design.customize))},p=()=>{u(),u=()=>{},v();let w=h(),S=f();m=g(),u=Dv(n,e,{...w,look:S},{picker:d,editor:()=>s?Ys(i,w,{tell:_,close:()=>{s=!1,p()}}):null,customize:()=>b(),fell:S!==w.look,drop:D=>{l||(o=D==="hole"?"galaxy":"plain",o==="plain"&&Kn.trip(),p())}})},b=()=>{s=!s,p()},y=w=>{if(l)return;let S=JSON.stringify(i);i=w,g()!==m?p():JSON.stringify(i)!==S&&v()},_=async(...w)=>{await ti(...w),o=null,Kn.reset(),y(await t())},x=w=>{l||(v(),d.append($("span",{class:"state bad"},w.message)))};p();let T=An(()=>t().then(y,()=>{}),Av);return()=>{l=!0,T(),u()}}function Dv(n,a,t,e){let r=document.documentElement.dataset.theme==="light",i=t.look!=="plain",o=t.background?qs(t.background):i||!r,s=$("div",{class:["stage",o===r?o?"night":"day":"",i?"":"bare",t.accent||t.background?"dyed":""].filter(Boolean).join(" "),style:Xs(t)}),l=$("aside",{});Ee(n,$("div",{class:"graph"},s,l));let u=B=>getComputedStyle(s).getPropertyValue(B).trim(),d={label:u("--g-label"),dim:u("--g-dim"),edge:u("--g-edge"),edgeOn:u("--g-edge-on"),back:u("--g-back"),backLine:u("--g-back-line"),shadow:u("--g-shadow")},{g:c,colors:h,names:f}=co(a,u("--g-other"),t.colors.length?t.colors:o?Ft:or),g=Rv(a,c);lo(c,g,h,mt(d.edge),Tv);let m=uo(c,Math.min(n.clientWidth||jl,n.clientHeight||jl),i?t.size:t.size*wv),v=i?t.glow:null;so();let p=i?$("canvas",{class:"sky"}):null,b=$("canvas",{class:"space"}),y=$("div",{class:"labels"}),_=$("div",{class:"canvas"}),x=$("div",{class:"canvas",style:"pointer-events:none"}),T=$("span",{class:"info"}),w=new Set,S=!1,D=c.nodes(),k=new Set([...D].sort((B,Y)=>c.getNodeAttribute(Y,"deg")-c.getNodeAttribute(B,"deg")).slice(0,vv)),R=new Set(k);c.forEachNode((B,Y)=>{Y.size>=ba&&R.add(B)});let E=[...R];for(let B of E)c.setNodeAttribute(B,"tag",vt(c.getNodeAttribute(B,"label")));let C=null,L=null,I=c.mapNodes((B,Y)=>Y.t).filter(B=>B>0),[M,N]=I.length?[Math.min(...I),Math.max(...I)]:[0,0],F=N,P=B=>!w.has(B.kind)&&(S||B.deg>0)&&(B.t===0||B.t<=F),G=!1,V=0,W=null,Z=!1,j=0,K=0,me=!1,fe=()=>{let[B,Y]=be?be.counts():[c.order-Ye.gone.size,c.size-Ye.cut.size];T.textContent=te.graph.nodes(B,c.order,Y)},Se="",ze=B=>{let{width:Y,height:de}=ae.getDimensions();return ks(B,Fr,Y,de)},je=()=>{let B=ae.getCamera().ratio,Y=[...k].filter(Q=>!Ye.gone.has(Q)).map(Q=>{let ce=c.getNodeAttributes(Q),Jr=ae.graphToViewport(ce);return{n:Q,x:Jr.x,y:Jr.y,r:ae.scaleSize(ce.size,B)*m,text:ce.tag}}),de=new Set(ze(Y)),se=[...de].join("\0");se!==Se&&(Se=se,ae.setNodesState([...k].filter(Q=>!de.has(Q)),{named:!1}),ae.setNodesState([...de],{named:!0}))},Fe=()=>{je(),Tn();let{width:B,height:Y}=ae.getDimensions(),de=Ls([[0,0],[B,0],[0,Y],[B,Y]].map(([Q,ce])=>ae.viewportToGraph({x:Q,y:ce}))),se=Cs(c,de,ba*Ir(ae.getCamera().ratio),Ye.gone,_v);if(se.length){for(let Q of se){let ce=c.getNodeAttributes(Q);ce.tag=vt(ce.label),R.add(Q),E.push(Q)}ae.refresh({partialGraph:{nodes:se},schedule:!0}),G&&ae.setNodesState(se,{mute:!0})}},qe=B=>{clearTimeout(j),B&&(j=window.setTimeout(()=>qe(!1),xv)),!(B===Z||!W||B&&rt.order<=yv)&&(Z=B,W.setNodesState(rt.nodes(),{hush:B}))},Tn=()=>{if(!G)return;let B=ae.getCamera().ratio,Y=eu().map(se=>{let Q=rt.getNodeAttributes(se),ce=ae.graphToViewport(Q);return{n:se,x:ce.x,y:ce.y,r:ae.scaleSize(Q.size,B)*m,text:Q.tag}}),de=new Set(ze(Y).slice(0,Sv));rt.forEachNode((se,Q)=>{let ce=Q.pin||de.has(se);Q.plate!==ce&&rt.setNodeAttribute(se,"plate",ce)})},Xe=()=>{if(be)return be.light(C,L);let B=Jl(C??L,C===null?null:L)>0;B!==G&&ae.setNodesState(E,{mute:B}),G=B,Z=!1,B&&(W??=Nr(rt,x,d,m,v),W.setCustomBBox(ae.getBBox()),W.getCamera().setState(ae.getCamera().getState()),Tn()),ae.scheduleRender()},Xt=Vt(()=>{if(be){be.sift(P)&&fe();return}let B=Ye.sift(P);B.length&&(fe(),Fe(),G&&Xe(),B.some(Y=>R.has(Y))&&(clearTimeout(V),V=window.setTimeout(()=>ae.refresh({partialGraph:{nodes:[]},schedule:!0}),mv)))}),Kt=B=>`background:${B};--c:${B}`,Aa=B=>$("span",{class:"swatch",style:Kt(c.getNodeAttribute(B,"color"))}),Sn=B=>$("a",{href:"#",onclick:Y=>{Y.preventDefault(),Ke(B)}},Aa(B),c.getNodeAttribute(B,"label")),Yt=B=>{let Y=c.getNodeAttributes(B);Y.kind==="note"?Pa(`#/n/${B.slice(1)}`):Y.kind==="project"&&Pa(`#/p/${ai(Y.group)}`)},Ie=$("input",{type:"checkbox",checked:S,onchange:B=>{S=B.target.checked,Xt()}}),Xl=$("div",{class:"legend"},oo.map(B=>$("label",{},$("input",{type:"checkbox",checked:!0,onchange:Y=>{Y.target.checked?w.delete(B):w.add(B),Xt()}}),te.graph.kinds[B])),$("label",{},Ie,te.graph.orphans)),qr=()=>{let B=c.filterNodes((Q,ce)=>ce.kind==="note").sort((Q,ce)=>c.getNodeAttribute(ce,"deg")-c.getNodeAttribute(Q,"deg")).slice(0,pv),Y=(me?Ra:Ra.slice(0,Vl)).map(Q=>$("a",{href:"#",class:"team",style:`--c:${Q.color}`,onclick:ce=>{ce.preventDefault(),Ke(Q.hub)}},$("span",{class:"swatch",style:Kt(Q.color)}),Q.name,$("span",{class:"faint"},` \xB7 ${Q.count.toLocaleString("en-US")}`))),de=Ra.length-Vl,se=de>0?$("a",{href:"#",class:"more",onclick:Q=>{Q.preventDefault(),me=!me,qr()}},me?te.graph.fewer:te.graph.more(de)):null;Ee(l,$("h2",{style:"margin-top:0"},te.graph.show),Xl,Y.length?$("h2",{},te.graph.groups):null,...Y,se,$("h2",{},te.graph.hubs),...B.map(Sn))},Xr=()=>{let B=e.editor();B?Ee(l,B):qr()},Kl=B=>{let Y=c.getNodeAttributes(B),de=c.neighbors(B).sort((se,Q)=>c.getNodeAttribute(Q,"deg")-c.getNodeAttribute(se,"deg"));Ee(l,$("div",{class:"detail"},$("button",{class:"back",onclick:()=>Ke(null)},`\u2190 ${te.graph.back}`),$("h3",{},Y.label),$("div",{class:"meta"},[te.graph.kinds[Y.kind],Y.t?te.ago(ni(Y.t)):"",h.has(Y.cluster)?f.get(Y.cluster):""].filter(Boolean).join(" \xB7 ")),$("div",{class:"actions"},Y.kind==="session"?null:$("button",{class:"primary",onclick:()=>Yt(B)},te.graph.open),$("button",{onclick:()=>Kr(B)},te.graph.center)),$("h2",{},te.graph.connections,$("span",{class:"n"},de.length)),de.length?de.map(Sn):$("div",{class:"faint"},te.graph.alone)))},Kr=B=>{if(be)return be.center(B);let Y=ae.getNodeDisplayData(B);if(!Y)return;let de=c.filterNeighbors(B,se=>!Ye.gone.has(se)).map(se=>{let Q=ae.getNodeDisplayData(se);return Q?Math.hypot(Q.x-Y.x,Q.y-Y.y):0});ae.getCamera().animate({x:Y.x,y:Y.y,ratio:Ms(de)},{duration:Ev})},Ke=B=>{C=B,Xe(),B?(Kl(B),Kr(B)):(Xr(),be?.center(null))},Yl=$("input",{type:"search",class:"find",placeholder:te.graph.find,onkeydown:B=>{if(B.key!=="Enter")return;let Y=B.target.value.trim().toLowerCase();if(!Y)return Ke(null);let de=c.filterNodes((se,Q)=>Q.label.toLowerCase().includes(Y));de.sort((se,Q)=>+(c.getNodeAttribute(Q,"kind")==="project")-+(c.getNodeAttribute(se,"kind")==="project")||c.getNodeAttribute(Q,"deg")-c.getNodeAttribute(se,"deg")),de.length&&Ke(de[0])}}),Yr=$("span",{},te.graph.all),wa=jr(M,N),Zl=$("input",{type:"range",min:0,max:wa,step:1,value:wa,"aria-label":te.graph.until,oninput:B=>{let Y=Number(B.target.value);F=Wl(M,N,Y),Yr.textContent=Y>=wa?te.graph.all:`${te.graph.until} ${Hl(F)}`,Xt()}}),be=t.look==="hole"?Ol(b,y,c,g,sr(c,h,f),t,{hover:B=>{L=B,Xe()},click:B=>Ke(B),open:B=>Yt(B),lost:()=>e.drop("hole")}):null;S=Ie.checked=be!==null;let Ql=e.fell||t.look==="hole"&&!be?te.graph.lost:be?te.graph.focusSpace:te.graph.focus;Ee(s,...be?[b,y]:[p,_,x],$("div",{class:"tools"},Yl,e.picker,T),$("div",{class:"hint-box"},Ql),N>M?$("div",{class:"time"},Zl,Yr):null);let Ra=sr(c,h,f);if(Xr(),be)return be.sift(P),fe(),()=>be.stop();let ae;try{ae=Vs(c,_,d,m,v)}catch{return i?queueMicrotask(()=>e.drop("galaxy")):Ee(s,$("div",{class:"empty",style:"margin:24px"},te.graph.unsupported)),()=>{}}let Da=!1,Zr=()=>{if(!Da){if(Da=!0,i)return e.drop("galaxy");Ee(s,$("div",{class:"empty",style:"margin:24px"},te.graph.unsupported))}};_.addEventListener("webglcontextlost",Zr,!0),x.addEventListener("webglcontextlost",Zr,!0);let Ye=Gs(c,ae),{top:rt,spot:Jl,ranked:eu}=Ns(c,Ye.gone);ae.addCustomLayerProgram("veil","veil",Os(mt(d.dim),Us(mt(d.edge)),()=>G)),Ye.sift(P),je(),fe();let La=p?cl(p,ae,{ring:u("--g-ring"),dust:u("--g-dust")},t.dust):null,ka=i&&t.motion>0?Js({live:ae,canvas:_,busy:()=>G,paint:B=>{La?.draw(B),G&&W?.scheduleRender()},settle:Fe,speed:t.motion}):null;La?.draw(),K=window.setTimeout(Fe,$l),ae.getCamera().on("updated",B=>{ka?.own()||(ka?.poke(),La?.draw(),clearTimeout(K),K=window.setTimeout(Fe,$l),G&&(W?.getCamera().setState(B),qe(!0)))});let tu=el(()=>W??=Nr(rt,x,d,m,v),bv);ae.on("enterNode",({node:B})=>{L=B,Xe()}),ae.on("leaveNode",()=>{L=null,Xe()}),ae.on("clickNode",({node:B})=>Ke(B===C?null:B)),ae.on("clickStage",()=>Ke(null)),ae.on("doubleClickNode",({node:B})=>Yt(B));let Qr=()=>{d.edgeOn=u("--g-edge-on"),W?.kill(),W=null,G&&Xe()};return window.addEventListener("accent",Qr),()=>{Da=!0,window.removeEventListener("accent",Qr),clearTimeout(V),clearTimeout(j),clearTimeout(K),ka?.stop(),tu(),W?.kill(),ae.kill()}}export{Yb as graph};
