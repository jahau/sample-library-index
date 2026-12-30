import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

// jsdom has neither of these.
HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
  this.open = true;
};
HTMLCanvasElement.prototype.getContext = () => null;

afterEach(cleanup);
