export type RouteImageryProvider =
  | "mapillary"
  | "panoramax"
  | "mixed"
  | "none";

export interface RouteImageryFrame {
  distance_m: number;
  image_id: string;
  thumb_url: string;
  image_url: string;
  compass_deg: number;
  is_pano: boolean;
}

export interface RouteImageryManifest {
  provider: RouteImageryProvider;
  coverage_pct: number;
  frames: RouteImageryFrame[];
}
