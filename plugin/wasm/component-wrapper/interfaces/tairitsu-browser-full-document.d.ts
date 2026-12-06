/** @module Interface tairitsu-browser:full/document@0.2.0 **/
export function elementFromPoint(x: number, y: number): bigint | undefined;
export function createElement(localName: string, options: string | undefined): bigint;
export function createElementNs(namespace: string | undefined, qualifiedName: string, options: string | undefined): bigint;
export function createTextNode(data: string): bigint;
export function getBody(): bigint | undefined;
