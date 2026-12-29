export class Gesture {
  start(item, place = false) {
    this.item = item;
    this.place = place;
    this.t = 0;
  }

  update(dt, held) {
    this.t = Math.min(1, (this.t ?? 1) + dt / (this.place ? 0.27 : 0.32));
    const t = this.t;
    const pulse = (x) => x <= 0 || x >= 1 ? 0 : Math.sin(Math.PI * x) ** 2;
    this.wind = this.place ? 0 : pulse(t / 0.46);
    this.reach = this.place ? pulse(t ** 0.78) : pulse((t - 0.19) / 0.81);
    return t < 0.48 && this.item !== undefined ? this.item : held;
  }
}
