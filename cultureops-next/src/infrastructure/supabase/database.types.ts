// Generated from BALabs Supabase public schema on 2026-12-02.
// Regenerate after reviewed schema changes; never edit generated definitions by hand.

export type Json =
  | string
  | number
  | boolean
  | null
  | { [key: string]: Json | undefined }
  | Json[]

export type Database = {
  // Allows to automatically instantiate createClient with right options
  // instead of createClient<Database, { PostgrestVersion: 'XX' }>(URL, KEY)
  __InternalSupabase: {
    PostgrestVersion: "14.18"
  }
  public: {
    Tables: {
      alerts: {
        Row: {
          approved_at: string | null
          approved_by: string | null
          category_id: string | null
          created_at: string
          id: string
          incident_id: string
          lot_id: string | null
          prepared_by: string
          product_id: string | null
          public_summary: string
          public_title: string
          published_at: string | null
          scope_type: string
          status: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          approved_at?: string | null
          approved_by?: string | null
          category_id?: string | null
          created_at?: string
          id?: string
          incident_id: string
          lot_id?: string | null
          prepared_by: string
          product_id?: string | null
          public_summary: string
          public_title: string
          published_at?: string | null
          scope_type: string
          status?: string
          updated_at?: string
        }
        Update: {
          approved_at?: string | null
          approved_by?: string | null
          category_id?: string | null
          created_at?: string
          id?: string
          incident_id?: string
          lot_id?: string | null
          prepared_by?: string
          product_id?: string | null
          public_summary?: string
          public_title?: string
          published_at?: string | null
          scope_type?: string
          status?: string
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "alerts_category_id_fkey"
            columns: ["category_id"]
            isOneToOne: false
            referencedRelation: "product_categories"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "alerts_incident_id_fkey"
            columns: ["incident_id"]
            isOneToOne: false
            referencedRelation: "incidents"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "alerts_lot_id_fkey"
            columns: ["lot_id"]
            isOneToOne: false
            referencedRelation: "lots"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "alerts_product_id_fkey"
            columns: ["product_id"]
            isOneToOne: false
            referencedRelation: "products"
            referencedColumns: ["id"]
          },
        ]
      }
      analyses: {
        Row: {
          created_at: string
          experiment_id: string | null
          id: string
          method: string | null
          name: string
          organization_id: string
          output: NonNullable<Json>
          parameters: NonNullable<Json>
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          experiment_id?: string | null
          id?: string
          method?: string | null
          name: string
          organization_id: string
          output?: NonNullable<Json>
          parameters?: NonNullable<Json>
        }
        Update: {
          created_at?: string
          experiment_id?: string | null
          id?: string
          method?: string | null
          name?: string
          organization_id?: string
          output?: NonNullable<Json>
          parameters?: NonNullable<Json>
        }
        Relationships: [
          {
            foreignKeyName: "analyses_organization_id_experiment_id_fkey"
            columns: ["organization_id", "experiment_id"]
            isOneToOne: false
            referencedRelation: "experiments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "analyses_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      audit_events: {
        Row: {
          action: string
          actor_id: string | null
          created_at: string
          id: string
          metadata: NonNullable<Json>
          occurred_at: string
          outcome: string
          request_id: string | null
          target_id: string
          target_type: string
        }
        ComputedFields: never
        Insert: {
          action: string
          actor_id?: string | null
          created_at?: string
          id?: string
          metadata?: NonNullable<Json>
          occurred_at?: string
          outcome: string
          request_id?: string | null
          target_id: string
          target_type: string
        }
        Update: {
          action?: string
          actor_id?: string | null
          created_at?: string
          id?: string
          metadata?: NonNullable<Json>
          occurred_at?: string
          outcome?: string
          request_id?: string | null
          target_id?: string
          target_type?: string
        }
        Relationships: []
      }
      batch_inputs: {
        Row: {
          batch_id: string
          created_at: string
          id: string
          input_batch_id: string | null
          input_material_id: string | null
          metadata: NonNullable<Json>
          organization_id: string
          quantity: number | null
          role: string
          unit_code: string | null
        }
        ComputedFields: never
        Insert: {
          batch_id: string
          created_at?: string
          id?: string
          input_batch_id?: string | null
          input_material_id?: string | null
          metadata?: NonNullable<Json>
          organization_id: string
          quantity?: number | null
          role?: string
          unit_code?: string | null
        }
        Update: {
          batch_id?: string
          created_at?: string
          id?: string
          input_batch_id?: string | null
          input_material_id?: string | null
          metadata?: NonNullable<Json>
          organization_id?: string
          quantity?: number | null
          role?: string
          unit_code?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "batch_inputs_batch_fk"
            columns: ["organization_id", "batch_id"]
            isOneToOne: false
            referencedRelation: "batches"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batch_inputs_input_batch_fk"
            columns: ["organization_id", "input_batch_id"]
            isOneToOne: false
            referencedRelation: "batches"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batch_inputs_input_material_fk"
            columns: ["organization_id", "input_material_id"]
            isOneToOne: false
            referencedRelation: "materials"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batch_inputs_input_material_fk"
            columns: ["organization_id", "input_material_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organization_id", "material_id"]
          },
        ]
      }
      batch_performance_observations: {
        Row: {
          batch_id: string
          created_at: string
          event_id: string | null
          exclusion_reason: string | null
          experimental_unit_id: string | null
          id: string
          instrument: string | null
          measurement_method: string | null
          metadata: NonNullable<Json>
          metric_code: string
          numeric_value: number | null
          observed_at: string
          organization_id: string
          quality_state: string
          text_value: string | null
          unit_code: string | null
        }
        ComputedFields: never
        Insert: {
          batch_id: string
          created_at?: string
          event_id?: string | null
          exclusion_reason?: string | null
          experimental_unit_id?: string | null
          id?: string
          instrument?: string | null
          measurement_method?: string | null
          metadata?: NonNullable<Json>
          metric_code: string
          numeric_value?: number | null
          observed_at?: string
          organization_id: string
          quality_state?: string
          text_value?: string | null
          unit_code?: string | null
        }
        Update: {
          batch_id?: string
          created_at?: string
          event_id?: string | null
          exclusion_reason?: string | null
          experimental_unit_id?: string | null
          id?: string
          instrument?: string | null
          measurement_method?: string | null
          metadata?: NonNullable<Json>
          metric_code?: string
          numeric_value?: number | null
          observed_at?: string
          organization_id?: string
          quality_state?: string
          text_value?: string | null
          unit_code?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "batch_performance_batch_tenant_fk"
            columns: ["organization_id", "batch_id"]
            isOneToOne: false
            referencedRelation: "batches"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batch_performance_event_tenant_fk"
            columns: ["organization_id", "event_id"]
            isOneToOne: false
            referencedRelation: "events"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batch_performance_observations_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "batch_performance_unit_tenant_fk"
            columns: ["organization_id", "experimental_unit_id"]
            isOneToOne: false
            referencedRelation: "experimental_units"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      batch_qc_checks: {
        Row: {
          batch_id: string
          check_code: string
          checked_at: string | null
          checked_by: string | null
          created_at: string
          id: string
          label: string
          measured_value: number | null
          notes: string | null
          organization_id: string
          status: string
          unit_code: string | null
          value_text: string | null
        }
        ComputedFields: never
        Insert: {
          batch_id: string
          check_code: string
          checked_at?: string | null
          checked_by?: string | null
          created_at?: string
          id?: string
          label: string
          measured_value?: number | null
          notes?: string | null
          organization_id: string
          status?: string
          unit_code?: string | null
          value_text?: string | null
        }
        Update: {
          batch_id?: string
          check_code?: string
          checked_at?: string | null
          checked_by?: string | null
          created_at?: string
          id?: string
          label?: string
          measured_value?: number | null
          notes?: string | null
          organization_id?: string
          status?: string
          unit_code?: string | null
          value_text?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "batch_qc_checks_batch_fk"
            columns: ["organization_id", "batch_id"]
            isOneToOne: false
            referencedRelation: "batches"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batch_qc_checks_unit_fk"
            columns: ["unit_code"]
            isOneToOne: false
            referencedRelation: "units"
            referencedColumns: ["code"]
          },
        ]
      }
      batch_qc_templates: {
        Row: {
          batch_type: string
          check_code: string
          created_at: string
          default_unit_code: string | null
          description: string | null
          id: string
          label: string
          organization_id: string
          required: boolean
          sequence_no: number
        }
        ComputedFields: never
        Insert: {
          batch_type: string
          check_code: string
          created_at?: string
          default_unit_code?: string | null
          description?: string | null
          id?: string
          label: string
          organization_id: string
          required?: boolean
          sequence_no?: number
        }
        Update: {
          batch_type?: string
          check_code?: string
          created_at?: string
          default_unit_code?: string | null
          description?: string | null
          id?: string
          label?: string
          organization_id?: string
          required?: boolean
          sequence_no?: number
        }
        Relationships: [
          {
            foreignKeyName: "batch_qc_templates_unit_fk"
            columns: ["default_unit_code"]
            isOneToOne: false
            referencedRelation: "units"
            referencedColumns: ["code"]
          },
        ]
      }
      batch_stages: {
        Row: {
          batch_id: string
          completed_at: string | null
          created_at: string
          id: string
          metadata: NonNullable<Json>
          notes: string | null
          organization_id: string
          planned_start_at: string | null
          sequence_no: number
          stage_code: string
          started_at: string | null
          status: string
        }
        ComputedFields: never
        Insert: {
          batch_id: string
          completed_at?: string | null
          created_at?: string
          id?: string
          metadata?: NonNullable<Json>
          notes?: string | null
          organization_id: string
          planned_start_at?: string | null
          sequence_no: number
          stage_code: string
          started_at?: string | null
          status?: string
        }
        Update: {
          batch_id?: string
          completed_at?: string | null
          created_at?: string
          id?: string
          metadata?: NonNullable<Json>
          notes?: string | null
          organization_id?: string
          planned_start_at?: string | null
          sequence_no?: number
          stage_code?: string
          started_at?: string | null
          status?: string
        }
        Relationships: [
          {
            foreignKeyName: "batch_stages_batch_fk"
            columns: ["organization_id", "batch_id"]
            isOneToOne: false
            referencedRelation: "batches"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      batch_substrate_components: {
        Row: {
          component_code: string | null
          component_name: string
          component_role: string
          created_at: string
          id: string
          material_id: string | null
          moisture_pct: number | null
          notes: string | null
          organization_id: string
          percentage: number | null
          percentage_basis: string
          quantity: number
          sequence_no: number
          substrate_profile_id: string
          supplier_lot: string | null
          unit_code: string
        }
        ComputedFields: never
        Insert: {
          component_code?: string | null
          component_name: string
          component_role?: string
          created_at?: string
          id?: string
          material_id?: string | null
          moisture_pct?: number | null
          notes?: string | null
          organization_id: string
          percentage?: number | null
          percentage_basis?: string
          quantity: number
          sequence_no?: number
          substrate_profile_id: string
          supplier_lot?: string | null
          unit_code: string
        }
        Update: {
          component_code?: string | null
          component_name?: string
          component_role?: string
          created_at?: string
          id?: string
          material_id?: string | null
          moisture_pct?: number | null
          notes?: string | null
          organization_id?: string
          percentage?: number | null
          percentage_basis?: string
          quantity?: number
          sequence_no?: number
          substrate_profile_id?: string
          supplier_lot?: string | null
          unit_code?: string
        }
        Relationships: [
          {
            foreignKeyName: "batch_substrate_components_material_fk"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "materials"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batch_substrate_components_material_fk"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organization_id", "material_id"]
          },
          {
            foreignKeyName: "batch_substrate_components_profile_fk"
            columns: ["organization_id", "substrate_profile_id"]
            isOneToOne: false
            referencedRelation: "batch_substrate_profiles"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      batch_substrate_profiles: {
        Row: {
          batch_id: string
          composition_basis: string
          created_at: string
          ec_ms_cm: number | null
          final_wet_mass_kg: number | null
          formulation_id: string | null
          id: string
          initial_dry_mass_kg: number | null
          initial_wet_mass_kg: number | null
          measured_moisture_pct: number | null
          organization_id: string
          ph_value: number | null
          preparation_notes: string | null
          record_status: string
          substrate_family: string
          substrate_label: string | null
          supplementation: NonNullable<Json>
          target_moisture_pct: number | null
          total_supplement_pct: number | null
          updated_at: string
          verified_at: string | null
          verified_by: string | null
        }
        ComputedFields: never
        Insert: {
          batch_id: string
          composition_basis?: string
          created_at?: string
          ec_ms_cm?: number | null
          final_wet_mass_kg?: number | null
          formulation_id?: string | null
          id?: string
          initial_dry_mass_kg?: number | null
          initial_wet_mass_kg?: number | null
          measured_moisture_pct?: number | null
          organization_id: string
          ph_value?: number | null
          preparation_notes?: string | null
          record_status?: string
          substrate_family?: string
          substrate_label?: string | null
          supplementation?: NonNullable<Json>
          target_moisture_pct?: number | null
          total_supplement_pct?: number | null
          updated_at?: string
          verified_at?: string | null
          verified_by?: string | null
        }
        Update: {
          batch_id?: string
          composition_basis?: string
          created_at?: string
          ec_ms_cm?: number | null
          final_wet_mass_kg?: number | null
          formulation_id?: string | null
          id?: string
          initial_dry_mass_kg?: number | null
          initial_wet_mass_kg?: number | null
          measured_moisture_pct?: number | null
          organization_id?: string
          ph_value?: number | null
          preparation_notes?: string | null
          record_status?: string
          substrate_family?: string
          substrate_label?: string | null
          supplementation?: NonNullable<Json>
          target_moisture_pct?: number | null
          total_supplement_pct?: number | null
          updated_at?: string
          verified_at?: string | null
          verified_by?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "batch_substrate_profiles_batch_fk"
            columns: ["organization_id", "batch_id"]
            isOneToOne: true
            referencedRelation: "batches"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batch_substrate_profiles_formulation_fk"
            columns: ["organization_id", "formulation_id"]
            isOneToOne: false
            referencedRelation: "formulations"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batch_substrate_profiles_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      batches: {
        Row: {
          batch_code: string
          batch_type: string
          completed_at: string | null
          created_at: string
          culture_id: string | null
          current_stage: string | null
          environment_id: string | null
          id: string
          location_id: string | null
          material_id: string | null
          metadata: NonNullable<Json>
          name: string
          organization_id: string
          planned_at: string | null
          protocol_version_id: string | null
          quantity_actual: number | null
          quantity_planned: number | null
          quantity_unit_code: string | null
          started_at: string | null
          status: string
        }
        ComputedFields: never
        Insert: {
          batch_code: string
          batch_type: string
          completed_at?: string | null
          created_at?: string
          culture_id?: string | null
          current_stage?: string | null
          environment_id?: string | null
          id?: string
          location_id?: string | null
          material_id?: string | null
          metadata?: NonNullable<Json>
          name: string
          organization_id: string
          planned_at?: string | null
          protocol_version_id?: string | null
          quantity_actual?: number | null
          quantity_planned?: number | null
          quantity_unit_code?: string | null
          started_at?: string | null
          status?: string
        }
        Update: {
          batch_code?: string
          batch_type?: string
          completed_at?: string | null
          created_at?: string
          culture_id?: string | null
          current_stage?: string | null
          environment_id?: string | null
          id?: string
          location_id?: string | null
          material_id?: string | null
          metadata?: NonNullable<Json>
          name?: string
          organization_id?: string
          planned_at?: string | null
          protocol_version_id?: string | null
          quantity_actual?: number | null
          quantity_planned?: number | null
          quantity_unit_code?: string | null
          started_at?: string | null
          status?: string
        }
        Relationships: [
          {
            foreignKeyName: "batches_culture_fk"
            columns: ["organization_id", "culture_id"]
            isOneToOne: false
            referencedRelation: "cultures"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batches_environment_fk"
            columns: ["organization_id", "environment_id"]
            isOneToOne: false
            referencedRelation: "environments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batches_location_fk"
            columns: ["organization_id", "location_id"]
            isOneToOne: false
            referencedRelation: "locations"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batches_material_fk"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "materials"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batches_material_fk"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organization_id", "material_id"]
          },
          {
            foreignKeyName: "batches_org_fk"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "batches_protocol_version_fk"
            columns: ["organization_id", "protocol_version_id"]
            isOneToOne: false
            referencedRelation: "protocol_versions"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "batches_quantity_unit_fk"
            columns: ["quantity_unit_code"]
            isOneToOne: false
            referencedRelation: "units"
            referencedColumns: ["code"]
          },
        ]
      }
      biological_contexts: {
        Row: {
          context_tags: string[]
          created_at: string
          cultivar_code: string | null
          culture_id: string | null
          culture_stage: string
          domain: string
          environment_id: string
          id: string
          organism_kind: string
          organization_id: string
          plant_culture_id: string | null
          production_system: string
          strain_code: string | null
          substrate_code: string | null
          taxon_code: string | null
          valid_from: string
          valid_to: string | null
        }
        ComputedFields: never
        Insert: {
          context_tags?: string[]
          created_at?: string
          cultivar_code?: string | null
          culture_id?: string | null
          culture_stage: string
          domain: string
          environment_id: string
          id?: string
          organism_kind: string
          organization_id: string
          plant_culture_id?: string | null
          production_system: string
          strain_code?: string | null
          substrate_code?: string | null
          taxon_code?: string | null
          valid_from: string
          valid_to?: string | null
        }
        Update: {
          context_tags?: string[]
          created_at?: string
          cultivar_code?: string | null
          culture_id?: string | null
          culture_stage?: string
          domain?: string
          environment_id?: string
          id?: string
          organism_kind?: string
          organization_id?: string
          plant_culture_id?: string | null
          production_system?: string
          strain_code?: string | null
          substrate_code?: string | null
          taxon_code?: string | null
          valid_from?: string
          valid_to?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "biological_contexts_culture_fk"
            columns: ["organization_id", "culture_id"]
            isOneToOne: false
            referencedRelation: "cultures"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "biological_contexts_environment_fk"
            columns: ["organization_id", "environment_id"]
            isOneToOne: false
            referencedRelation: "environments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "biological_contexts_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "biological_contexts_plant_fk"
            columns: ["organization_id", "plant_culture_id"]
            isOneToOne: false
            referencedRelation: "plant_cultures"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      biological_parameter_reference_evidence: {
        Row: {
          created_at: string
          id: string
          organization_id: string
          parameter_reference_id: string
          profile_evidence_id: string
          relationship_note: string | null
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          id?: string
          organization_id: string
          parameter_reference_id: string
          profile_evidence_id: string
          relationship_note?: string | null
        }
        Update: {
          created_at?: string
          id?: string
          organization_id?: string
          parameter_reference_id?: string
          profile_evidence_id?: string
          relationship_note?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "biological_parameter_reference_evidence_evidence_fk"
            columns: ["organization_id", "profile_evidence_id"]
            isOneToOne: false
            referencedRelation: "biological_profile_evidence"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "biological_parameter_reference_evidence_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "biological_parameter_reference_evidence_reference_fk"
            columns: ["organization_id", "parameter_reference_id"]
            isOneToOne: false
            referencedRelation: "biological_parameter_references"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      biological_parameter_references: {
        Row: {
          biological_profile_id: string
          created_at: string
          evidence: NonNullable<Json>
          id: string
          maximum_value: number | null
          minimum_value: number | null
          organization_id: string
          parameter_code: string
          parameter_label: string | null
          reference_kind: string
          severity: string
          unit_code: string
          updated_at: string
          valid_from: string
          valid_to: string | null
          validation_status: string
        }
        ComputedFields: never
        Insert: {
          biological_profile_id: string
          created_at?: string
          evidence?: NonNullable<Json>
          id?: string
          maximum_value?: number | null
          minimum_value?: number | null
          organization_id: string
          parameter_code: string
          parameter_label?: string | null
          reference_kind?: string
          severity?: string
          unit_code: string
          updated_at?: string
          valid_from?: string
          valid_to?: string | null
          validation_status?: string
        }
        Update: {
          biological_profile_id?: string
          created_at?: string
          evidence?: NonNullable<Json>
          id?: string
          maximum_value?: number | null
          minimum_value?: number | null
          organization_id?: string
          parameter_code?: string
          parameter_label?: string | null
          reference_kind?: string
          severity?: string
          unit_code?: string
          updated_at?: string
          valid_from?: string
          valid_to?: string | null
          validation_status?: string
        }
        Relationships: [
          {
            foreignKeyName: "biological_parameter_references_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "biological_parameter_references_profile_fk"
            columns: ["organization_id", "biological_profile_id"]
            isOneToOne: false
            referencedRelation: "biological_strain_profiles"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      biological_profile_evidence: {
        Row: {
          biological_profile_id: string
          claim_text: string
          created_at: string
          evidence_role: string
          evidence_strength: string
          experimental_conditions: NonNullable<Json>
          extraction_notes: string | null
          id: string
          lifecycle_stage: string | null
          organization_id: string
          page_or_section: string | null
          parameter_code: string | null
          reported_value: NonNullable<Json>
          reviewed_at: string | null
          reviewed_by: string | null
          source_id: string
        }
        ComputedFields: never
        Insert: {
          biological_profile_id: string
          claim_text: string
          created_at?: string
          evidence_role: string
          evidence_strength?: string
          experimental_conditions?: NonNullable<Json>
          extraction_notes?: string | null
          id?: string
          lifecycle_stage?: string | null
          organization_id: string
          page_or_section?: string | null
          parameter_code?: string | null
          reported_value?: NonNullable<Json>
          reviewed_at?: string | null
          reviewed_by?: string | null
          source_id: string
        }
        Update: {
          biological_profile_id?: string
          claim_text?: string
          created_at?: string
          evidence_role?: string
          evidence_strength?: string
          experimental_conditions?: NonNullable<Json>
          extraction_notes?: string | null
          id?: string
          lifecycle_stage?: string | null
          organization_id?: string
          page_or_section?: string | null
          parameter_code?: string | null
          reported_value?: NonNullable<Json>
          reviewed_at?: string | null
          reviewed_by?: string | null
          source_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "biological_profile_evidence_organization_id_biological_pro_fkey"
            columns: ["organization_id", "biological_profile_id"]
            isOneToOne: false
            referencedRelation: "biological_strain_profiles"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "biological_profile_evidence_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "biological_profile_evidence_organization_id_source_id_fkey"
            columns: ["organization_id", "source_id"]
            isOneToOne: false
            referencedRelation: "biological_reference_sources"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      biological_reference_sources: {
        Row: {
          abstract_or_summary: string | null
          accessed_at: string | null
          authors: string | null
          created_at: string
          doi: string | null
          id: string
          journal_or_publisher: string | null
          organization_id: string
          peer_reviewed: boolean | null
          publication_year: number | null
          review_notes: string | null
          source_hash: string | null
          source_quality: string
          source_type: string
          title: string
          updated_at: string
          url: string | null
        }
        ComputedFields: never
        Insert: {
          abstract_or_summary?: string | null
          accessed_at?: string | null
          authors?: string | null
          created_at?: string
          doi?: string | null
          id?: string
          journal_or_publisher?: string | null
          organization_id: string
          peer_reviewed?: boolean | null
          publication_year?: number | null
          review_notes?: string | null
          source_hash?: string | null
          source_quality?: string
          source_type: string
          title: string
          updated_at?: string
          url?: string | null
        }
        Update: {
          abstract_or_summary?: string | null
          accessed_at?: string | null
          authors?: string | null
          created_at?: string
          doi?: string | null
          id?: string
          journal_or_publisher?: string | null
          organization_id?: string
          peer_reviewed?: boolean | null
          publication_year?: number | null
          review_notes?: string | null
          source_hash?: string | null
          source_quality?: string
          source_type?: string
          title?: string
          updated_at?: string
          url?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "biological_reference_sources_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      biological_strain_profiles: {
        Row: {
          created_at: string
          evidence: NonNullable<Json>
          id: string
          lifecycle_stage: string
          organization_id: string
          parameter_ranges: NonNullable<Json>
          profile_code: string
          profile_version: string
          scientific_name: string
          source_reviewed_at: string | null
          strain_code: string | null
          strain_id: string | null
          strain_name: string | null
          updated_at: string
          valid_from: string
          valid_to: string | null
          validation_notes: string | null
          validation_status: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          evidence?: NonNullable<Json>
          id?: string
          lifecycle_stage: string
          organization_id: string
          parameter_ranges?: NonNullable<Json>
          profile_code: string
          profile_version: string
          scientific_name: string
          source_reviewed_at?: string | null
          strain_code?: string | null
          strain_id?: string | null
          strain_name?: string | null
          updated_at?: string
          valid_from?: string
          valid_to?: string | null
          validation_notes?: string | null
          validation_status?: string
        }
        Update: {
          created_at?: string
          evidence?: NonNullable<Json>
          id?: string
          lifecycle_stage?: string
          organization_id?: string
          parameter_ranges?: NonNullable<Json>
          profile_code?: string
          profile_version?: string
          scientific_name?: string
          source_reviewed_at?: string | null
          strain_code?: string | null
          strain_id?: string | null
          strain_name?: string | null
          updated_at?: string
          valid_from?: string
          valid_to?: string | null
          validation_notes?: string | null
          validation_status?: string
        }
        Relationships: [
          {
            foreignKeyName: "biological_strain_profiles_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "biological_strain_profiles_strain_org_fk"
            columns: ["organization_id", "strain_id"]
            isOneToOne: false
            referencedRelation: "strains"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      claims: {
        Row: {
          claim_text: string
          created_at: string
          evidence_level: Database["public"]["Enums"]["evidence_level"]
          id: string
          organization_id: string
          subject_id: string
          subject_type: string
        }
        ComputedFields: never
        Insert: {
          claim_text: string
          created_at?: string
          evidence_level: Database["public"]["Enums"]["evidence_level"]
          id?: string
          organization_id: string
          subject_id: string
          subject_type: string
        }
        Update: {
          claim_text?: string
          created_at?: string
          evidence_level?: Database["public"]["Enums"]["evidence_level"]
          id?: string
          organization_id?: string
          subject_id?: string
          subject_type?: string
        }
        Relationships: [
          {
            foreignKeyName: "claims_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      commons_datasets: {
        Row: {
          code: string
          created_at: string
          description: string | null
          id: string
          name: string
          source_policy: NonNullable<Json>
          status: string
          version: string
        }
        ComputedFields: never
        Insert: {
          code: string
          created_at?: string
          description?: string | null
          id?: string
          name: string
          source_policy?: NonNullable<Json>
          status?: string
          version: string
        }
        Update: {
          code?: string
          created_at?: string
          description?: string | null
          id?: string
          name?: string
          source_policy?: NonNullable<Json>
          status?: string
          version?: string
        }
        Relationships: []
      }
      culture_data_consents: {
        Row: {
          created_at: string
          id: string
          organization_id: string
          research_opt_in_at: string | null
          research_statistics_opt_in: boolean
          terms_accepted_at: string
          terms_version: string
          user_id: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          id?: string
          organization_id: string
          research_opt_in_at?: string | null
          research_statistics_opt_in?: boolean
          terms_accepted_at?: string
          terms_version: string
          user_id: string
        }
        Update: {
          created_at?: string
          id?: string
          organization_id?: string
          research_opt_in_at?: string | null
          research_statistics_opt_in?: boolean
          terms_accepted_at?: string
          terms_version?: string
          user_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "culture_data_consents_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      culture_types: {
        Row: {
          code: string
          label: string
          parent_code: string | null
        }
        ComputedFields: never
        Insert: {
          code: string
          label: string
          parent_code?: string | null
        }
        Update: {
          code?: string
          label?: string
          parent_code?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "culture_types_parent_code_fkey"
            columns: ["parent_code"]
            isOneToOne: false
            referencedRelation: "culture_types"
            referencedColumns: ["code"]
          },
        ]
      }
      cultures: {
        Row: {
          biological_strain_profile_id: string | null
          code: string
          created_at: string
          culture_type: string
          environment_id: string | null
          experiment_id: string | null
          experimental_unit_id: string | null
          id: string
          material_id: string
          medium_batch_id: string | null
          metadata: NonNullable<Json>
          notion_page_id: string | null
          notion_sync_error: string | null
          notion_sync_status: string
          notion_synced_at: string | null
          organization_id: string
          parent_culture_id: string | null
          protocol_version_id: string | null
          started_at: string | null
        }
        ComputedFields: never
        Insert: {
          biological_strain_profile_id?: string | null
          code: string
          created_at?: string
          culture_type: string
          environment_id?: string | null
          experiment_id?: string | null
          experimental_unit_id?: string | null
          id?: string
          material_id: string
          medium_batch_id?: string | null
          metadata?: NonNullable<Json>
          notion_page_id?: string | null
          notion_sync_error?: string | null
          notion_sync_status?: string
          notion_synced_at?: string | null
          organization_id: string
          parent_culture_id?: string | null
          protocol_version_id?: string | null
          started_at?: string | null
        }
        Update: {
          biological_strain_profile_id?: string | null
          code?: string
          created_at?: string
          culture_type?: string
          environment_id?: string | null
          experiment_id?: string | null
          experimental_unit_id?: string | null
          id?: string
          material_id?: string
          medium_batch_id?: string | null
          metadata?: NonNullable<Json>
          notion_page_id?: string | null
          notion_sync_error?: string | null
          notion_sync_status?: string
          notion_synced_at?: string | null
          organization_id?: string
          parent_culture_id?: string | null
          protocol_version_id?: string | null
          started_at?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "cultures_biological_strain_profile_org_fk"
            columns: ["organization_id", "biological_strain_profile_id"]
            isOneToOne: false
            referencedRelation: "biological_strain_profiles"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "cultures_culture_type_fkey"
            columns: ["culture_type"]
            isOneToOne: false
            referencedRelation: "culture_types"
            referencedColumns: ["code"]
          },
          {
            foreignKeyName: "cultures_medium_batch_fk"
            columns: ["organization_id", "medium_batch_id"]
            isOneToOne: false
            referencedRelation: "batches"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "cultures_organization_id_environment_id_fkey"
            columns: ["organization_id", "environment_id"]
            isOneToOne: false
            referencedRelation: "environments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "cultures_organization_id_experiment_id_fkey"
            columns: ["organization_id", "experiment_id"]
            isOneToOne: false
            referencedRelation: "experiments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "cultures_organization_id_experimental_unit_id_fkey"
            columns: ["organization_id", "experimental_unit_id"]
            isOneToOne: false
            referencedRelation: "experimental_units"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "cultures_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "cultures_organization_id_material_id_fkey"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "materials"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "cultures_organization_id_material_id_fkey"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organization_id", "material_id"]
          },
          {
            foreignKeyName: "cultures_organization_id_parent_culture_id_fkey"
            columns: ["organization_id", "parent_culture_id"]
            isOneToOne: false
            referencedRelation: "cultures"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "cultures_organization_id_protocol_version_id_fkey"
            columns: ["organization_id", "protocol_version_id"]
            isOneToOne: false
            referencedRelation: "protocol_versions"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      derived_formula_registry: {
        Row: {
          assumptions: string[]
          created_at: string
          domain: string
          evidence_refs: NonNullable<Json>
          formula_code: string
          formula_definition: NonNullable<Json>
          formula_version: string
          id: string
          implementation_key: string
          input_contract: NonNullable<Json>
          limitations: string[]
          organization_id: string | null
          output_metric_code: string
          output_unit_code: string | null
          status: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          assumptions?: string[]
          created_at?: string
          domain: string
          evidence_refs?: NonNullable<Json>
          formula_code: string
          formula_definition: NonNullable<Json>
          formula_version: string
          id?: string
          implementation_key: string
          input_contract: NonNullable<Json>
          limitations?: string[]
          organization_id?: string | null
          output_metric_code: string
          output_unit_code?: string | null
          status?: string
          updated_at?: string
        }
        Update: {
          assumptions?: string[]
          created_at?: string
          domain?: string
          evidence_refs?: NonNullable<Json>
          formula_code?: string
          formula_definition?: NonNullable<Json>
          formula_version?: string
          id?: string
          implementation_key?: string
          input_contract?: NonNullable<Json>
          limitations?: string[]
          organization_id?: string | null
          output_metric_code?: string
          output_unit_code?: string | null
          status?: string
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "derived_formula_registry_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "derived_formula_registry_output_metric_code_fkey"
            columns: ["output_metric_code"]
            isOneToOne: false
            referencedRelation: "variables"
            referencedColumns: ["code"]
          },
          {
            foreignKeyName: "derived_formula_registry_output_unit_code_fkey"
            columns: ["output_unit_code"]
            isOneToOne: false
            referencedRelation: "units"
            referencedColumns: ["code"]
          },
        ]
      }
      derived_metric_inputs: {
        Row: {
          created_at: string
          derived_metric_result_id: string
          id: string
          input_role: string
          organization_id: string
          source_batch_performance_observation_id: string | null
          source_measurement_id: string | null
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          derived_metric_result_id: string
          id?: string
          input_role?: string
          organization_id: string
          source_batch_performance_observation_id?: string | null
          source_measurement_id?: string | null
        }
        Update: {
          created_at?: string
          derived_metric_result_id?: string
          id?: string
          input_role?: string
          organization_id?: string
          source_batch_performance_observation_id?: string | null
          source_measurement_id?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "derived_metric_inputs_batch_observation_fk"
            columns: [
              "organization_id",
              "source_batch_performance_observation_id",
            ]
            isOneToOne: false
            referencedRelation: "batch_performance_observations"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "derived_metric_inputs_measurement_fk"
            columns: ["organization_id", "source_measurement_id"]
            isOneToOne: false
            referencedRelation: "measurements"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "derived_metric_inputs_result_fk"
            columns: ["organization_id", "derived_metric_result_id"]
            isOneToOne: false
            referencedRelation: "derived_metric_results"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      derived_metric_results: {
        Row: {
          computed_at: string
          created_at: string
          created_by: string | null
          derivation_status: string
          domain: string
          formula_code: string
          formula_version: string
          id: string
          idempotency_key: string
          input_snapshot: NonNullable<Json>
          limitations: string[]
          metric_code: string
          numeric_value: number | null
          organization_id: string
          quality_state: Database["public"]["Enums"]["quality_state"]
          subject_id: string | null
          subject_kind: string
          text_value: string | null
          unit_code: string | null
        }
        ComputedFields: never
        Insert: {
          computed_at?: string
          created_at?: string
          created_by?: string | null
          derivation_status?: string
          domain: string
          formula_code: string
          formula_version: string
          id?: string
          idempotency_key: string
          input_snapshot?: NonNullable<Json>
          limitations?: string[]
          metric_code: string
          numeric_value?: number | null
          organization_id: string
          quality_state?: Database["public"]["Enums"]["quality_state"]
          subject_id?: string | null
          subject_kind: string
          text_value?: string | null
          unit_code?: string | null
        }
        Update: {
          computed_at?: string
          created_at?: string
          created_by?: string | null
          derivation_status?: string
          domain?: string
          formula_code?: string
          formula_version?: string
          id?: string
          idempotency_key?: string
          input_snapshot?: NonNullable<Json>
          limitations?: string[]
          metric_code?: string
          numeric_value?: number | null
          organization_id?: string
          quality_state?: Database["public"]["Enums"]["quality_state"]
          subject_id?: string | null
          subject_kind?: string
          text_value?: string | null
          unit_code?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "derived_metric_results_metric_code_fkey"
            columns: ["metric_code"]
            isOneToOne: false
            referencedRelation: "variables"
            referencedColumns: ["code"]
          },
          {
            foreignKeyName: "derived_metric_results_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "derived_metric_results_unit_code_fkey"
            columns: ["unit_code"]
            isOneToOne: false
            referencedRelation: "units"
            referencedColumns: ["code"]
          },
        ]
      }
      documents: {
        Row: {
          archived_at: string | null
          byte_size: number
          classification: string
          created_at: string
          description: string | null
          id: string
          lot_id: string | null
          mime_type: string
          original_filename: string
          product_id: string | null
          published_at: string | null
          published_by: string | null
          storage_path: string
          title: string
          uploaded_by: string
        }
        ComputedFields: never
        Insert: {
          archived_at?: string | null
          byte_size: number
          classification?: string
          created_at?: string
          description?: string | null
          id?: string
          lot_id?: string | null
          mime_type: string
          original_filename: string
          product_id?: string | null
          published_at?: string | null
          published_by?: string | null
          storage_path: string
          title?: string
          uploaded_by: string
        }
        Update: {
          archived_at?: string | null
          byte_size?: number
          classification?: string
          created_at?: string
          description?: string | null
          id?: string
          lot_id?: string | null
          mime_type?: string
          original_filename?: string
          product_id?: string | null
          published_at?: string | null
          published_by?: string | null
          storage_path?: string
          title?: string
          uploaded_by?: string
        }
        Relationships: [
          {
            foreignKeyName: "documents_lot_id_fkey"
            columns: ["lot_id"]
            isOneToOne: false
            referencedRelation: "lots"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "documents_product_id_fkey"
            columns: ["product_id"]
            isOneToOne: false
            referencedRelation: "products"
            referencedColumns: ["id"]
          },
        ]
      }
      domain_interpretation_profiles: {
        Row: {
          created_at: string
          domain: string
          id: string
          organization_id: string
          profile_code: string
          profile_version: string
          rules: NonNullable<Json>
          status: string
          valid_from: string
          valid_to: string | null
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          domain: string
          id?: string
          organization_id: string
          profile_code: string
          profile_version: string
          rules?: NonNullable<Json>
          status?: string
          valid_from: string
          valid_to?: string | null
        }
        Update: {
          created_at?: string
          domain?: string
          id?: string
          organization_id?: string
          profile_code?: string
          profile_version?: string
          rules?: NonNullable<Json>
          status?: string
          valid_from?: string
          valid_to?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "domain_interpretation_profiles_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      domain_variable_catalog: {
        Row: {
          category: string
          comparison_policy: string
          context_requirements: string[]
          created_at: string
          domain: string
          metadata: NonNullable<Json>
          status: string
          variable_code: string
        }
        ComputedFields: never
        Insert: {
          category: string
          comparison_policy?: string
          context_requirements?: string[]
          created_at?: string
          domain: string
          metadata?: NonNullable<Json>
          status?: string
          variable_code: string
        }
        Update: {
          category?: string
          comparison_policy?: string
          context_requirements?: string[]
          created_at?: string
          domain?: string
          metadata?: NonNullable<Json>
          status?: string
          variable_code?: string
        }
        Relationships: [
          {
            foreignKeyName: "domain_variable_catalog_variable_code_fkey"
            columns: ["variable_code"]
            isOneToOne: false
            referencedRelation: "variables"
            referencedColumns: ["code"]
          },
        ]
      }
      engine_job_leases: {
        Row: {
          attempt: number
          expires_at: string
          heartbeat_at: string
          job_id: string
          lease_token: string
          leased_at: string
          worker_id: string
        }
        ComputedFields: never
        Insert: {
          attempt: number
          expires_at: string
          heartbeat_at?: string
          job_id: string
          lease_token: string
          leased_at?: string
          worker_id: string
        }
        Update: {
          attempt?: number
          expires_at?: string
          heartbeat_at?: string
          job_id?: string
          lease_token?: string
          leased_at?: string
          worker_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "engine_job_leases_job_id_fkey"
            columns: ["job_id"]
            isOneToOne: true
            referencedRelation: "engine_jobs"
            referencedColumns: ["id"]
          },
        ]
      }
      engine_job_runs: {
        Row: {
          attempt: number
          error: Json | null
          finished_at: string | null
          id: string
          input_snapshot: NonNullable<Json>
          job_id: string
          lease_token: string
          organization_id: string
          output_snapshot: Json | null
          started_at: string
          status: string
          worker_id: string
        }
        ComputedFields: never
        Insert: {
          attempt: number
          error?: Json | null
          finished_at?: string | null
          id?: string
          input_snapshot?: NonNullable<Json>
          job_id: string
          lease_token: string
          organization_id: string
          output_snapshot?: Json | null
          started_at?: string
          status?: string
          worker_id: string
        }
        Update: {
          attempt?: number
          error?: Json | null
          finished_at?: string | null
          id?: string
          input_snapshot?: NonNullable<Json>
          job_id?: string
          lease_token?: string
          organization_id?: string
          output_snapshot?: Json | null
          started_at?: string
          status?: string
          worker_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "engine_job_runs_job_org_fk"
            columns: ["organization_id", "job_id"]
            isOneToOne: false
            referencedRelation: "engine_jobs"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "engine_job_runs_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      engine_jobs: {
        Row: {
          attempts: number
          available_at: string
          completed_at: string | null
          contract_version: string
          correlation_id: string | null
          created_at: string
          created_by: string | null
          engine_code: string
          id: string
          idempotency_key: string | null
          last_error: Json | null
          max_attempts: number
          organization_id: string
          parent_job_id: string | null
          payload: NonNullable<Json>
          priority: number
          result: Json | null
          started_at: string | null
          status: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          attempts?: number
          available_at?: string
          completed_at?: string | null
          contract_version: string
          correlation_id?: string | null
          created_at?: string
          created_by?: string | null
          engine_code: string
          id?: string
          idempotency_key?: string | null
          last_error?: Json | null
          max_attempts?: number
          organization_id: string
          parent_job_id?: string | null
          payload?: NonNullable<Json>
          priority?: number
          result?: Json | null
          started_at?: string | null
          status?: string
          updated_at?: string
        }
        Update: {
          attempts?: number
          available_at?: string
          completed_at?: string | null
          contract_version?: string
          correlation_id?: string | null
          created_at?: string
          created_by?: string | null
          engine_code?: string
          id?: string
          idempotency_key?: string | null
          last_error?: Json | null
          max_attempts?: number
          organization_id?: string
          parent_job_id?: string | null
          payload?: NonNullable<Json>
          priority?: number
          result?: Json | null
          started_at?: string | null
          status?: string
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "engine_jobs_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "engine_jobs_parent_fk"
            columns: ["organization_id", "parent_job_id"]
            isOneToOne: false
            referencedRelation: "engine_jobs"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      engine_registry: {
        Row: {
          capabilities: string[]
          config: NonNullable<Json>
          contract_version: string
          created_at: string
          description: string | null
          display_name: string
          domain: string
          engine_code: string
          entrypoint: string
          execution_mode: string
          health_status: string
          id: string
          implementation_version: string
          input_schema: NonNullable<Json>
          last_healthcheck_at: string | null
          max_attempts: number
          organization_id: string | null
          output_schema: NonNullable<Json>
          status: string
          timeout_seconds: number
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          capabilities?: string[]
          config?: NonNullable<Json>
          contract_version: string
          created_at?: string
          description?: string | null
          display_name: string
          domain: string
          engine_code: string
          entrypoint: string
          execution_mode?: string
          health_status?: string
          id?: string
          implementation_version: string
          input_schema?: NonNullable<Json>
          last_healthcheck_at?: string | null
          max_attempts?: number
          organization_id?: string | null
          output_schema?: NonNullable<Json>
          status?: string
          timeout_seconds?: number
          updated_at?: string
        }
        Update: {
          capabilities?: string[]
          config?: NonNullable<Json>
          contract_version?: string
          created_at?: string
          description?: string | null
          display_name?: string
          domain?: string
          engine_code?: string
          entrypoint?: string
          execution_mode?: string
          health_status?: string
          id?: string
          implementation_version?: string
          input_schema?: NonNullable<Json>
          last_healthcheck_at?: string | null
          max_attempts?: number
          organization_id?: string | null
          output_schema?: NonNullable<Json>
          status?: string
          timeout_seconds?: number
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "engine_registry_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      environment_context_profile_sensors: {
        Row: {
          created_at: string
          id: string
          organization_id: string
          profile_id: string
          sensor_id: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          id?: string
          organization_id: string
          profile_id: string
          sensor_id: string
        }
        Update: {
          created_at?: string
          id?: string
          organization_id?: string
          profile_id?: string
          sensor_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "environment_context_profile_sensors_device_fk"
            columns: ["organization_id", "sensor_id"]
            isOneToOne: false
            referencedRelation: "iot_devices"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "environment_context_profile_sensors_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "environment_context_profile_sensors_profile_fk"
            columns: ["profile_id"]
            isOneToOne: false
            referencedRelation: "environment_context_profiles"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "environment_context_profile_sensors_profile_id_fkey"
            columns: ["profile_id"]
            isOneToOne: false
            referencedRelation: "environment_context_profiles"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "environment_context_profile_sensors_profile_tenant_fk"
            columns: ["organization_id", "profile_id"]
            isOneToOne: false
            referencedRelation: "environment_context_profiles"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      environment_context_profiles: {
        Row: {
          context_type: string
          created_at: string
          environment_id: string
          id: string
          label: string
          organization_id: string
          origin: string
          profile_code: string
          profile_version: string
          status: string
          timezone: string
          valid_from: string
          valid_to: string | null
        }
        ComputedFields: never
        Insert: {
          context_type: string
          created_at?: string
          environment_id: string
          id?: string
          label: string
          organization_id: string
          origin: string
          profile_code: string
          profile_version: string
          status?: string
          timezone: string
          valid_from: string
          valid_to?: string | null
        }
        Update: {
          context_type?: string
          created_at?: string
          environment_id?: string
          id?: string
          label?: string
          organization_id?: string
          origin?: string
          profile_code?: string
          profile_version?: string
          status?: string
          timezone?: string
          valid_from?: string
          valid_to?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "environment_context_profiles_environment_fk"
            columns: ["organization_id", "environment_id"]
            isOneToOne: false
            referencedRelation: "environments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "environment_context_profiles_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      environmental_observations: {
        Row: {
          data_family: string
          dataset_code: string
          id: string
          location_id: string
          metadata: NonNullable<Json>
          observed_at: string
          organization_id: string
          provider_code: string
          quality_flag: string | null
          retrieved_at: string
          source_url: string | null
          spatial_resolution_m: number | null
          unit_code: string | null
          value: number | null
          variable_code: string
        }
        ComputedFields: never
        Insert: {
          data_family: string
          dataset_code: string
          id?: string
          location_id: string
          metadata?: NonNullable<Json>
          observed_at: string
          organization_id: string
          provider_code: string
          quality_flag?: string | null
          retrieved_at?: string
          source_url?: string | null
          spatial_resolution_m?: number | null
          unit_code?: string | null
          value?: number | null
          variable_code: string
        }
        Update: {
          data_family?: string
          dataset_code?: string
          id?: string
          location_id?: string
          metadata?: NonNullable<Json>
          observed_at?: string
          organization_id?: string
          provider_code?: string
          quality_flag?: string | null
          retrieved_at?: string
          source_url?: string | null
          spatial_resolution_m?: number | null
          unit_code?: string | null
          value?: number | null
          variable_code?: string
        }
        Relationships: [
          {
            foreignKeyName: "environmental_observations_location_fk"
            columns: ["organization_id", "location_id"]
            isOneToOne: false
            referencedRelation: "locations"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "environmental_observations_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      environments: {
        Row: {
          created_at: string
          id: string
          location_id: string | null
          metadata: NonNullable<Json>
          name: string
          organization_id: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          id?: string
          location_id?: string | null
          metadata?: NonNullable<Json>
          name: string
          organization_id: string
        }
        Update: {
          created_at?: string
          id?: string
          location_id?: string | null
          metadata?: NonNullable<Json>
          name?: string
          organization_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "environments_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "environments_organization_id_location_id_fkey"
            columns: ["organization_id", "location_id"]
            isOneToOne: false
            referencedRelation: "locations"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      events: {
        Row: {
          actor_user_id: string | null
          batch_id: string | null
          created_at: string
          culture_id: string | null
          environment_id: string | null
          event_type: string
          experimental_unit_id: string | null
          id: string
          location_id: string | null
          material_id: string | null
          occurred_at: string
          organization_id: string
          payload: NonNullable<Json>
          plant_culture_id: string | null
          sample_id: string | null
        }
        ComputedFields: never
        Insert: {
          actor_user_id?: string | null
          batch_id?: string | null
          created_at?: string
          culture_id?: string | null
          environment_id?: string | null
          event_type: string
          experimental_unit_id?: string | null
          id?: string
          location_id?: string | null
          material_id?: string | null
          occurred_at?: string
          organization_id: string
          payload?: NonNullable<Json>
          plant_culture_id?: string | null
          sample_id?: string | null
        }
        Update: {
          actor_user_id?: string | null
          batch_id?: string | null
          created_at?: string
          culture_id?: string | null
          environment_id?: string | null
          event_type?: string
          experimental_unit_id?: string | null
          id?: string
          location_id?: string | null
          material_id?: string | null
          occurred_at?: string
          organization_id?: string
          payload?: NonNullable<Json>
          plant_culture_id?: string | null
          sample_id?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "events_batch_fk"
            columns: ["organization_id", "batch_id"]
            isOneToOne: false
            referencedRelation: "batches"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "events_organization_id_culture_id_fkey"
            columns: ["organization_id", "culture_id"]
            isOneToOne: false
            referencedRelation: "cultures"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "events_organization_id_environment_id_fkey"
            columns: ["organization_id", "environment_id"]
            isOneToOne: false
            referencedRelation: "environments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "events_organization_id_experimental_unit_id_fkey"
            columns: ["organization_id", "experimental_unit_id"]
            isOneToOne: false
            referencedRelation: "experimental_units"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "events_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "events_organization_id_location_id_fkey"
            columns: ["organization_id", "location_id"]
            isOneToOne: false
            referencedRelation: "locations"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "events_organization_id_material_id_fkey"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "materials"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "events_organization_id_material_id_fkey"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organization_id", "material_id"]
          },
          {
            foreignKeyName: "events_organization_id_sample_id_fkey"
            columns: ["organization_id", "sample_id"]
            isOneToOne: false
            referencedRelation: "samples"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "events_organization_plant_culture_fk"
            columns: ["organization_id", "plant_culture_id"]
            isOneToOne: false
            referencedRelation: "plant_cultures"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      evidence: {
        Row: {
          claim_id: string
          created_at: string
          evidence_type: string
          id: string
          metadata: NonNullable<Json>
          organization_id: string
          source_id: string | null
          source_type: string | null
          strength: string | null
        }
        ComputedFields: never
        Insert: {
          claim_id: string
          created_at?: string
          evidence_type: string
          id?: string
          metadata?: NonNullable<Json>
          organization_id: string
          source_id?: string | null
          source_type?: string | null
          strength?: string | null
        }
        Update: {
          claim_id?: string
          created_at?: string
          evidence_type?: string
          id?: string
          metadata?: NonNullable<Json>
          organization_id?: string
          source_id?: string | null
          source_type?: string | null
          strength?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "evidence_organization_id_claim_id_fkey"
            columns: ["organization_id", "claim_id"]
            isOneToOne: false
            referencedRelation: "claims"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "evidence_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      experimental_units: {
        Row: {
          batch_id: string | null
          created_at: string
          experiment_id: string
          id: string
          metadata: NonNullable<Json>
          organization_id: string
          replicate_no: number | null
          treatment_code: string | null
          unit_code: string
        }
        ComputedFields: never
        Insert: {
          batch_id?: string | null
          created_at?: string
          experiment_id: string
          id?: string
          metadata?: NonNullable<Json>
          organization_id: string
          replicate_no?: number | null
          treatment_code?: string | null
          unit_code: string
        }
        Update: {
          batch_id?: string | null
          created_at?: string
          experiment_id?: string
          id?: string
          metadata?: NonNullable<Json>
          organization_id?: string
          replicate_no?: number | null
          treatment_code?: string | null
          unit_code?: string
        }
        Relationships: [
          {
            foreignKeyName: "experimental_units_batch_tenant_fk"
            columns: ["organization_id", "batch_id"]
            isOneToOne: false
            referencedRelation: "batches"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "experimental_units_organization_id_experiment_id_fkey"
            columns: ["organization_id", "experiment_id"]
            isOneToOne: false
            referencedRelation: "experiments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "experimental_units_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      experiments: {
        Row: {
          code: string
          created_at: string
          design: NonNullable<Json>
          id: string
          name: string
          organization_id: string
          project_id: string | null
        }
        ComputedFields: never
        Insert: {
          code: string
          created_at?: string
          design?: NonNullable<Json>
          id?: string
          name: string
          organization_id: string
          project_id?: string | null
        }
        Update: {
          code?: string
          created_at?: string
          design?: NonNullable<Json>
          id?: string
          name?: string
          organization_id?: string
          project_id?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "experiments_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "experiments_organization_id_project_id_fkey"
            columns: ["organization_id", "project_id"]
            isOneToOne: false
            referencedRelation: "projects"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      formulations: {
        Row: {
          code: string
          components: NonNullable<Json>
          created_at: string
          id: string
          name: string
          organization_id: string
        }
        ComputedFields: never
        Insert: {
          code: string
          components?: NonNullable<Json>
          created_at?: string
          id?: string
          name: string
          organization_id: string
        }
        Update: {
          code?: string
          components?: NonNullable<Json>
          created_at?: string
          id?: string
          name?: string
          organization_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "formulations_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      incidents: {
        Row: {
          category_id: string | null
          corrective_actions: string | null
          created_at: string
          created_by: string
          id: string
          internal_description: string | null
          lot_id: string | null
          product_id: string | null
          resolved_at: string | null
          root_cause: string | null
          scope_type: string
          severity: string
          status: string
          title: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          category_id?: string | null
          corrective_actions?: string | null
          created_at?: string
          created_by: string
          id?: string
          internal_description?: string | null
          lot_id?: string | null
          product_id?: string | null
          resolved_at?: string | null
          root_cause?: string | null
          scope_type: string
          severity: string
          status?: string
          title: string
          updated_at?: string
        }
        Update: {
          category_id?: string | null
          corrective_actions?: string | null
          created_at?: string
          created_by?: string
          id?: string
          internal_description?: string | null
          lot_id?: string | null
          product_id?: string | null
          resolved_at?: string | null
          root_cause?: string | null
          scope_type?: string
          severity?: string
          status?: string
          title?: string
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "incidents_category_id_fkey"
            columns: ["category_id"]
            isOneToOne: false
            referencedRelation: "product_categories"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "incidents_lot_id_fkey"
            columns: ["lot_id"]
            isOneToOne: false
            referencedRelation: "lots"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "incidents_product_id_fkey"
            columns: ["product_id"]
            isOneToOne: false
            referencedRelation: "products"
            referencedColumns: ["id"]
          },
        ]
      }
      iot_devices: {
        Row: {
          created_at: string
          device_code: string
          device_type: string
          enabled: boolean
          environment_id: string
          id: string
          last_seen_at: string | null
          metadata: NonNullable<Json>
          organization_id: string
          token_rotated_at: string
          token_sha256: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          device_code: string
          device_type: string
          enabled?: boolean
          environment_id: string
          id?: string
          last_seen_at?: string | null
          metadata?: NonNullable<Json>
          organization_id: string
          token_rotated_at?: string
          token_sha256: string
        }
        Update: {
          created_at?: string
          device_code?: string
          device_type?: string
          enabled?: boolean
          environment_id?: string
          id?: string
          last_seen_at?: string | null
          metadata?: NonNullable<Json>
          organization_id?: string
          token_rotated_at?: string
          token_sha256?: string
        }
        Relationships: [
          {
            foreignKeyName: "iot_devices_organization_id_environment_id_fkey"
            columns: ["organization_id", "environment_id"]
            isOneToOne: false
            referencedRelation: "environments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "iot_devices_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      iot_ingest_receipts: {
        Row: {
          device_id: string
          error_code: string | null
          id: string
          message_id: string
          metadata: NonNullable<Json>
          payload_sha256: string
          processed_at: string | null
          received_at: string
          status: string
        }
        ComputedFields: never
        Insert: {
          device_id: string
          error_code?: string | null
          id?: string
          message_id: string
          metadata?: NonNullable<Json>
          payload_sha256: string
          processed_at?: string | null
          received_at?: string
          status?: string
        }
        Update: {
          device_id?: string
          error_code?: string | null
          id?: string
          message_id?: string
          metadata?: NonNullable<Json>
          payload_sha256?: string
          processed_at?: string | null
          received_at?: string
          status?: string
        }
        Relationships: [
          {
            foreignKeyName: "iot_ingest_receipts_device_id_fkey"
            columns: ["device_id"]
            isOneToOne: false
            referencedRelation: "iot_devices"
            referencedColumns: ["id"]
          },
        ]
      }
      locations: {
        Row: {
          code: string
          coordinate_accuracy_m: number | null
          coordinate_source: string | null
          created_at: string
          id: string
          latitude: number | null
          location_type: string | null
          longitude: number | null
          metadata: NonNullable<Json>
          name: string
          organization_id: string
          parent_location_id: string | null
        }
        ComputedFields: never
        Insert: {
          code: string
          coordinate_accuracy_m?: number | null
          coordinate_source?: string | null
          created_at?: string
          id?: string
          latitude?: number | null
          location_type?: string | null
          longitude?: number | null
          metadata?: NonNullable<Json>
          name: string
          organization_id: string
          parent_location_id?: string | null
        }
        Update: {
          code?: string
          coordinate_accuracy_m?: number | null
          coordinate_source?: string | null
          created_at?: string
          id?: string
          latitude?: number | null
          location_type?: string | null
          longitude?: number | null
          metadata?: NonNullable<Json>
          name?: string
          organization_id?: string
          parent_location_id?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "locations_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "locations_organization_id_parent_location_id_fkey"
            columns: ["organization_id", "parent_location_id"]
            isOneToOne: false
            referencedRelation: "locations"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      lot_events: {
        Row: {
          actor_id: string
          created_at: string
          details: NonNullable<Json>
          event_type: string
          id: string
          lot_id: string
          occurred_at: string
        }
        ComputedFields: never
        Insert: {
          actor_id: string
          created_at?: string
          details?: NonNullable<Json>
          event_type: string
          id?: string
          lot_id: string
          occurred_at?: string
        }
        Update: {
          actor_id?: string
          created_at?: string
          details?: NonNullable<Json>
          event_type?: string
          id?: string
          lot_id?: string
          occurred_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "lot_events_lot_id_fkey"
            columns: ["lot_id"]
            isOneToOne: false
            referencedRelation: "lots"
            referencedColumns: ["id"]
          },
        ]
      }
      lots: {
        Row: {
          created_at: string
          created_by: string
          expires_on: string | null
          id: string
          internal_notes: string | null
          lot_code: string
          manufactured_on: string | null
          product_id: string
          quantity: number | null
          quantity_unit: string | null
          status: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          created_by: string
          expires_on?: string | null
          id?: string
          internal_notes?: string | null
          lot_code: string
          manufactured_on?: string | null
          product_id: string
          quantity?: number | null
          quantity_unit?: string | null
          status?: string
          updated_at?: string
        }
        Update: {
          created_at?: string
          created_by?: string
          expires_on?: string | null
          id?: string
          internal_notes?: string | null
          lot_code?: string
          manufactured_on?: string | null
          product_id?: string
          quantity?: number | null
          quantity_unit?: string | null
          status?: string
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "lots_product_id_fkey"
            columns: ["product_id"]
            isOneToOne: false
            referencedRelation: "products"
            referencedColumns: ["id"]
          },
        ]
      }
      material_relationships: {
        Row: {
          child_material_id: string
          created_at: string
          id: string
          organization_id: string
          parent_material_id: string
          relationship_type: string
        }
        ComputedFields: never
        Insert: {
          child_material_id: string
          created_at?: string
          id?: string
          organization_id: string
          parent_material_id: string
          relationship_type: string
        }
        Update: {
          child_material_id?: string
          created_at?: string
          id?: string
          organization_id?: string
          parent_material_id?: string
          relationship_type?: string
        }
        Relationships: [
          {
            foreignKeyName: "material_relationships_organization_id_child_material_id_fkey"
            columns: ["organization_id", "child_material_id"]
            isOneToOne: false
            referencedRelation: "materials"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "material_relationships_organization_id_child_material_id_fkey"
            columns: ["organization_id", "child_material_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organization_id", "material_id"]
          },
          {
            foreignKeyName: "material_relationships_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "material_relationships_organization_id_parent_material_id_fkey"
            columns: ["organization_id", "parent_material_id"]
            isOneToOne: false
            referencedRelation: "materials"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "material_relationships_organization_id_parent_material_id_fkey"
            columns: ["organization_id", "parent_material_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organization_id", "material_id"]
          },
        ]
      }
      material_types: {
        Row: {
          code: string
          label: string
          parent_code: string | null
        }
        ComputedFields: never
        Insert: {
          code: string
          label: string
          parent_code?: string | null
        }
        Update: {
          code?: string
          label?: string
          parent_code?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "material_types_parent_code_fkey"
            columns: ["parent_code"]
            isOneToOne: false
            referencedRelation: "material_types"
            referencedColumns: ["code"]
          },
        ]
      }
      materials: {
        Row: {
          created_at: string
          generation: number | null
          id: string
          material_code: string
          material_type: string
          metadata: NonNullable<Json>
          organization_id: string
          parent_material_id: string | null
          state: Database["public"]["Enums"]["material_state"]
          strain_id: string | null
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          generation?: number | null
          id?: string
          material_code: string
          material_type: string
          metadata?: NonNullable<Json>
          organization_id: string
          parent_material_id?: string | null
          state?: Database["public"]["Enums"]["material_state"]
          strain_id?: string | null
        }
        Update: {
          created_at?: string
          generation?: number | null
          id?: string
          material_code?: string
          material_type?: string
          metadata?: NonNullable<Json>
          organization_id?: string
          parent_material_id?: string | null
          state?: Database["public"]["Enums"]["material_state"]
          strain_id?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "materials_material_type_fkey"
            columns: ["material_type"]
            isOneToOne: false
            referencedRelation: "material_types"
            referencedColumns: ["code"]
          },
          {
            foreignKeyName: "materials_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "materials_organization_id_parent_material_id_fkey"
            columns: ["organization_id", "parent_material_id"]
            isOneToOne: false
            referencedRelation: "materials"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "materials_organization_id_parent_material_id_fkey"
            columns: ["organization_id", "parent_material_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organization_id", "material_id"]
          },
          {
            foreignKeyName: "materials_organization_id_strain_id_fkey"
            columns: ["organization_id", "strain_id"]
            isOneToOne: false
            referencedRelation: "strains"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      measurement_replicate_summaries: {
        Row: {
          coefficient_of_variation_pct: number | null
          created_at: string
          domain: string
          id: string
          idempotency_key: string
          instrument: string | null
          mad_value: number | null
          maximum_value: number
          mean_value: number
          measured_at: string
          median_value: number
          method: string | null
          minimum_value: number
          organization_id: string
          outlier_measurement_ids: string[]
          replicate_count: number
          sample_sd: number | null
          subject_id: string
          subject_kind: string
          summary_metadata: NonNullable<Json>
          unit_code: string
          variable_code: string
        }
        ComputedFields: never
        Insert: {
          coefficient_of_variation_pct?: number | null
          created_at?: string
          domain: string
          id?: string
          idempotency_key: string
          instrument?: string | null
          mad_value?: number | null
          maximum_value: number
          mean_value: number
          measured_at: string
          median_value: number
          method?: string | null
          minimum_value: number
          organization_id: string
          outlier_measurement_ids?: string[]
          replicate_count: number
          sample_sd?: number | null
          subject_id: string
          subject_kind: string
          summary_metadata?: NonNullable<Json>
          unit_code: string
          variable_code: string
        }
        Update: {
          coefficient_of_variation_pct?: number | null
          created_at?: string
          domain?: string
          id?: string
          idempotency_key?: string
          instrument?: string | null
          mad_value?: number | null
          maximum_value?: number
          mean_value?: number
          measured_at?: string
          median_value?: number
          method?: string | null
          minimum_value?: number
          organization_id?: string
          outlier_measurement_ids?: string[]
          replicate_count?: number
          sample_sd?: number | null
          subject_id?: string
          subject_kind?: string
          summary_metadata?: NonNullable<Json>
          unit_code?: string
          variable_code?: string
        }
        Relationships: [
          {
            foreignKeyName: "measurement_replicate_summaries_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "measurement_replicate_summaries_unit_code_fkey"
            columns: ["unit_code"]
            isOneToOne: false
            referencedRelation: "units"
            referencedColumns: ["code"]
          },
          {
            foreignKeyName: "measurement_replicate_summaries_variable_code_fkey"
            columns: ["variable_code"]
            isOneToOne: false
            referencedRelation: "variables"
            referencedColumns: ["code"]
          },
        ]
      }
      measurement_replicate_summary_inputs: {
        Row: {
          created_at: string
          experimental_unit_id: string | null
          id: string
          measurement_id: string
          organization_id: string
          summary_id: string
          value_used: number
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          experimental_unit_id?: string | null
          id?: string
          measurement_id: string
          organization_id: string
          summary_id: string
          value_used: number
        }
        Update: {
          created_at?: string
          experimental_unit_id?: string | null
          id?: string
          measurement_id?: string
          organization_id?: string
          summary_id?: string
          value_used?: number
        }
        Relationships: [
          {
            foreignKeyName: "measurement_replicate_summary_inputs_measurement_fk"
            columns: ["organization_id", "measurement_id"]
            isOneToOne: false
            referencedRelation: "measurements"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "measurement_replicate_summary_inputs_summary_fk"
            columns: ["organization_id", "summary_id"]
            isOneToOne: false
            referencedRelation: "measurement_replicate_summaries"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      measurements: {
        Row: {
          created_at: string
          culture_id: string | null
          environment_id: string | null
          event_id: string | null
          exclusion_reason: string | null
          experimental_unit_id: string | null
          id: string
          instrument: string | null
          iot_device_id: string | null
          measured_at: string
          metadata: NonNullable<Json>
          method: string | null
          normalized_unit_code: string | null
          normalized_value: number | null
          organization_id: string
          plant_culture_id: string | null
          quality_state: Database["public"]["Enums"]["quality_state"]
          raw_unit_code: string
          raw_value: number
          result_id: string | null
          sample_id: string | null
          variable_code: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          culture_id?: string | null
          environment_id?: string | null
          event_id?: string | null
          exclusion_reason?: string | null
          experimental_unit_id?: string | null
          id?: string
          instrument?: string | null
          iot_device_id?: string | null
          measured_at?: string
          metadata?: NonNullable<Json>
          method?: string | null
          normalized_unit_code?: string | null
          normalized_value?: number | null
          organization_id: string
          plant_culture_id?: string | null
          quality_state?: Database["public"]["Enums"]["quality_state"]
          raw_unit_code: string
          raw_value: number
          result_id?: string | null
          sample_id?: string | null
          variable_code: string
        }
        Update: {
          created_at?: string
          culture_id?: string | null
          environment_id?: string | null
          event_id?: string | null
          exclusion_reason?: string | null
          experimental_unit_id?: string | null
          id?: string
          instrument?: string | null
          iot_device_id?: string | null
          measured_at?: string
          metadata?: NonNullable<Json>
          method?: string | null
          normalized_unit_code?: string | null
          normalized_value?: number | null
          organization_id?: string
          plant_culture_id?: string | null
          quality_state?: Database["public"]["Enums"]["quality_state"]
          raw_unit_code?: string
          raw_value?: number
          result_id?: string | null
          sample_id?: string | null
          variable_code?: string
        }
        Relationships: [
          {
            foreignKeyName: "measurements_normalized_unit_code_fkey"
            columns: ["normalized_unit_code"]
            isOneToOne: false
            referencedRelation: "units"
            referencedColumns: ["code"]
          },
          {
            foreignKeyName: "measurements_org_environment_fk"
            columns: ["organization_id", "environment_id"]
            isOneToOne: false
            referencedRelation: "environments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "measurements_org_iot_device_fk"
            columns: ["organization_id", "iot_device_id"]
            isOneToOne: false
            referencedRelation: "iot_devices"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "measurements_organization_id_culture_id_fkey"
            columns: ["organization_id", "culture_id"]
            isOneToOne: false
            referencedRelation: "cultures"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "measurements_organization_id_event_id_fkey"
            columns: ["organization_id", "event_id"]
            isOneToOne: false
            referencedRelation: "events"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "measurements_organization_id_experimental_unit_id_fkey"
            columns: ["organization_id", "experimental_unit_id"]
            isOneToOne: false
            referencedRelation: "experimental_units"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "measurements_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "measurements_organization_id_result_id_fkey"
            columns: ["organization_id", "result_id"]
            isOneToOne: false
            referencedRelation: "results"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "measurements_organization_id_sample_id_fkey"
            columns: ["organization_id", "sample_id"]
            isOneToOne: false
            referencedRelation: "samples"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "measurements_organization_plant_culture_fk"
            columns: ["organization_id", "plant_culture_id"]
            isOneToOne: false
            referencedRelation: "plant_cultures"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "measurements_raw_unit_code_fkey"
            columns: ["raw_unit_code"]
            isOneToOne: false
            referencedRelation: "units"
            referencedColumns: ["code"]
          },
          {
            foreignKeyName: "measurements_variable_code_fkey"
            columns: ["variable_code"]
            isOneToOne: false
            referencedRelation: "variables"
            referencedColumns: ["code"]
          },
        ]
      }
      media: {
        Row: {
          code: string
          created_at: string
          formulation_id: string | null
          id: string
          metadata: NonNullable<Json>
          name: string
          organization_id: string
        }
        ComputedFields: never
        Insert: {
          code: string
          created_at?: string
          formulation_id?: string | null
          id?: string
          metadata?: NonNullable<Json>
          name: string
          organization_id: string
        }
        Update: {
          code?: string
          created_at?: string
          formulation_id?: string | null
          id?: string
          metadata?: NonNullable<Json>
          name?: string
          organization_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "media_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "media_organization_id_formulation_id_fkey"
            columns: ["organization_id", "formulation_id"]
            isOneToOne: false
            referencedRelation: "formulations"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      notion_migration_rows: {
        Row: {
          error_code: string | null
          error_detail: string | null
          id: string
          migrated_at: string | null
          notion_page_id: string
          source_database: string
          source_last_edited_at: string | null
          source_snapshot: NonNullable<Json>
          status: Database["public"]["Enums"]["migration_status"]
          target_id: string | null
          target_table: string | null
        }
        ComputedFields: never
        Insert: {
          error_code?: string | null
          error_detail?: string | null
          id?: string
          migrated_at?: string | null
          notion_page_id: string
          source_database: string
          source_last_edited_at?: string | null
          source_snapshot?: NonNullable<Json>
          status?: Database["public"]["Enums"]["migration_status"]
          target_id?: string | null
          target_table?: string | null
        }
        Update: {
          error_code?: string | null
          error_detail?: string | null
          id?: string
          migrated_at?: string | null
          notion_page_id?: string
          source_database?: string
          source_last_edited_at?: string | null
          source_snapshot?: NonNullable<Json>
          status?: Database["public"]["Enums"]["migration_status"]
          target_id?: string | null
          target_table?: string | null
        }
        Relationships: []
      }
      observations: {
        Row: {
          culture_id: string | null
          event_id: string | null
          experimental_unit_id: string | null
          id: string
          metadata: NonNullable<Json>
          observed_at: string
          organization_id: string
          plant_culture_id: string | null
          quality_state: Database["public"]["Enums"]["quality_state"]
          sample_id: string | null
          value_text: string
          variable_code: string
        }
        ComputedFields: never
        Insert: {
          culture_id?: string | null
          event_id?: string | null
          experimental_unit_id?: string | null
          id?: string
          metadata?: NonNullable<Json>
          observed_at?: string
          organization_id: string
          plant_culture_id?: string | null
          quality_state?: Database["public"]["Enums"]["quality_state"]
          sample_id?: string | null
          value_text: string
          variable_code: string
        }
        Update: {
          culture_id?: string | null
          event_id?: string | null
          experimental_unit_id?: string | null
          id?: string
          metadata?: NonNullable<Json>
          observed_at?: string
          organization_id?: string
          plant_culture_id?: string | null
          quality_state?: Database["public"]["Enums"]["quality_state"]
          sample_id?: string | null
          value_text?: string
          variable_code?: string
        }
        Relationships: [
          {
            foreignKeyName: "observations_organization_id_culture_id_fkey"
            columns: ["organization_id", "culture_id"]
            isOneToOne: false
            referencedRelation: "cultures"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "observations_organization_id_event_id_fkey"
            columns: ["organization_id", "event_id"]
            isOneToOne: false
            referencedRelation: "events"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "observations_organization_id_experimental_unit_id_fkey"
            columns: ["organization_id", "experimental_unit_id"]
            isOneToOne: false
            referencedRelation: "experimental_units"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "observations_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "observations_organization_id_sample_id_fkey"
            columns: ["organization_id", "sample_id"]
            isOneToOne: false
            referencedRelation: "samples"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "observations_organization_plant_culture_fk"
            columns: ["organization_id", "plant_culture_id"]
            isOneToOne: false
            referencedRelation: "plant_cultures"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "observations_variable_code_fkey"
            columns: ["variable_code"]
            isOneToOne: false
            referencedRelation: "variables"
            referencedColumns: ["code"]
          },
        ]
      }
      order_items: {
        Row: {
          created_at: string
          id: string
          metadata: NonNullable<Json>
          order_id: string
          organization_id: string
          product_code: string
          quantity: number
          unit_code: string | null
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          id?: string
          metadata?: NonNullable<Json>
          order_id: string
          organization_id: string
          product_code: string
          quantity?: number
          unit_code?: string | null
        }
        Update: {
          created_at?: string
          id?: string
          metadata?: NonNullable<Json>
          order_id?: string
          organization_id?: string
          product_code?: string
          quantity?: number
          unit_code?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "order_items_organization_id_order_id_fkey"
            columns: ["organization_id", "order_id"]
            isOneToOne: false
            referencedRelation: "orders"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      orders: {
        Row: {
          completed_at: string | null
          created_at: string
          id: string
          metadata: NonNullable<Json>
          notes: string | null
          order_code: string
          organization_id: string
          requested_at: string
          status: string
        }
        ComputedFields: never
        Insert: {
          completed_at?: string | null
          created_at?: string
          id?: string
          metadata?: NonNullable<Json>
          notes?: string | null
          order_code: string
          organization_id: string
          requested_at?: string
          status?: string
        }
        Update: {
          completed_at?: string | null
          created_at?: string
          id?: string
          metadata?: NonNullable<Json>
          notes?: string | null
          order_code?: string
          organization_id?: string
          requested_at?: string
          status?: string
        }
        Relationships: [
          {
            foreignKeyName: "orders_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      organisms: {
        Row: {
          common_name: string | null
          created_at: string
          id: string
          scientific_name: string
          taxonomy_id: string | null
          taxonomy_source: string | null
        }
        ComputedFields: never
        Insert: {
          common_name?: string | null
          created_at?: string
          id?: string
          scientific_name: string
          taxonomy_id?: string | null
          taxonomy_source?: string | null
        }
        Update: {
          common_name?: string | null
          created_at?: string
          id?: string
          scientific_name?: string
          taxonomy_id?: string | null
          taxonomy_source?: string | null
        }
        Relationships: []
      }
      organization_members: {
        Row: {
          created_at: string
          organization_id: string
          role: Database["public"]["Enums"]["member_role"]
          user_id: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          organization_id: string
          role?: Database["public"]["Enums"]["member_role"]
          user_id: string
        }
        Update: {
          created_at?: string
          organization_id?: string
          role?: Database["public"]["Enums"]["member_role"]
          user_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "organization_members_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      organization_subscriptions: {
        Row: {
          created_at: string
          ends_at: string | null
          id: string
          metadata: NonNullable<Json>
          organization_id: string
          plan_id: string
          started_at: string
          status: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          ends_at?: string | null
          id?: string
          metadata?: NonNullable<Json>
          organization_id: string
          plan_id: string
          started_at?: string
          status?: string
        }
        Update: {
          created_at?: string
          ends_at?: string | null
          id?: string
          metadata?: NonNullable<Json>
          organization_id?: string
          plan_id?: string
          started_at?: string
          status?: string
        }
        Relationships: [
          {
            foreignKeyName: "organization_subscriptions_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "organization_subscriptions_plan_id_fkey"
            columns: ["plan_id"]
            isOneToOne: false
            referencedRelation: "service_plans"
            referencedColumns: ["id"]
          },
        ]
      }
      organizations: {
        Row: {
          code: string
          created_at: string
          id: string
          name: string
        }
        ComputedFields: never
        Insert: {
          code: string
          created_at?: string
          id?: string
          name: string
        }
        Update: {
          code?: string
          created_at?: string
          id?: string
          name?: string
        }
        Relationships: []
      }
      passport_versions: {
        Row: {
          id: string
          passport_id: string
          published_at: string
          published_by: string
          snapshot: NonNullable<Json>
          version: number
        }
        ComputedFields: never
        Insert: {
          id?: string
          passport_id: string
          published_at?: string
          published_by: string
          snapshot: NonNullable<Json>
          version: number
        }
        Update: {
          id?: string
          passport_id?: string
          published_at?: string
          published_by?: string
          snapshot?: NonNullable<Json>
          version?: number
        }
        Relationships: [
          {
            foreignKeyName: "passport_versions_passport_id_fkey"
            columns: ["passport_id"]
            isOneToOne: false
            referencedRelation: "passports"
            referencedColumns: ["id"]
          },
        ]
      }
      passports: {
        Row: {
          created_at: string
          current_version: number
          id: string
          lot_id: string
          published_at: string | null
          published_by: string | null
          qr_token_hash: string
          revoked_at: string | null
          revoked_by: string | null
          status: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          current_version?: number
          id?: string
          lot_id: string
          published_at?: string | null
          published_by?: string | null
          qr_token_hash: string
          revoked_at?: string | null
          revoked_by?: string | null
          status?: string
          updated_at?: string
        }
        Update: {
          created_at?: string
          current_version?: number
          id?: string
          lot_id?: string
          published_at?: string | null
          published_by?: string | null
          qr_token_hash?: string
          revoked_at?: string | null
          revoked_by?: string | null
          status?: string
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "passports_lot_id_fkey"
            columns: ["lot_id"]
            isOneToOne: true
            referencedRelation: "lots"
            referencedColumns: ["id"]
          },
        ]
      }
      plant_cultures: {
        Row: {
          code: string
          created_at: string
          crop_type: string
          cultivar_name: string
          environment_id: string | null
          id: string
          location_id: string | null
          metadata: NonNullable<Json>
          notes: string | null
          organization_id: string
          quantity: number
          species_name: string
          started_at: string | null
          status: string
          substrate: string | null
          unit_code: string
        }
        ComputedFields: never
        Insert: {
          code: string
          created_at?: string
          crop_type: string
          cultivar_name: string
          environment_id?: string | null
          id?: string
          location_id?: string | null
          metadata?: NonNullable<Json>
          notes?: string | null
          organization_id: string
          quantity?: number
          species_name: string
          started_at?: string | null
          status?: string
          substrate?: string | null
          unit_code?: string
        }
        Update: {
          code?: string
          created_at?: string
          crop_type?: string
          cultivar_name?: string
          environment_id?: string | null
          id?: string
          location_id?: string | null
          metadata?: NonNullable<Json>
          notes?: string | null
          organization_id?: string
          quantity?: number
          species_name?: string
          started_at?: string | null
          status?: string
          substrate?: string | null
          unit_code?: string
        }
        Relationships: [
          {
            foreignKeyName: "plant_cultures_environment_fk"
            columns: ["organization_id", "environment_id"]
            isOneToOne: false
            referencedRelation: "environments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "plant_cultures_location_fk"
            columns: ["organization_id", "location_id"]
            isOneToOne: false
            referencedRelation: "locations"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "plant_cultures_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      product_categories: {
        Row: {
          code: string
          created_at: string
          id: string
          is_active: boolean
          name_ar: string | null
          name_en: string | null
          name_fr: string
          name_pt: string | null
          sort_order: number
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          code: string
          created_at?: string
          id?: string
          is_active?: boolean
          name_ar?: string | null
          name_en?: string | null
          name_fr: string
          name_pt?: string | null
          sort_order?: number
          updated_at?: string
        }
        Update: {
          code?: string
          created_at?: string
          id?: string
          is_active?: boolean
          name_ar?: string | null
          name_en?: string | null
          name_fr?: string
          name_pt?: string | null
          sort_order?: number
          updated_at?: string
        }
        Relationships: []
      }
      products: {
        Row: {
          category_id: string
          code: string
          created_at: string
          created_by: string
          id: string
          internal_description: string | null
          lifecycle_status: string
          name_ar: string | null
          name_en: string | null
          name_fr: string
          name_pt: string | null
          public_description_fr: string | null
          public_usage_fr: string | null
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          category_id: string
          code: string
          created_at?: string
          created_by: string
          id?: string
          internal_description?: string | null
          lifecycle_status?: string
          name_ar?: string | null
          name_en?: string | null
          name_fr: string
          name_pt?: string | null
          public_description_fr?: string | null
          public_usage_fr?: string | null
          updated_at?: string
        }
        Update: {
          category_id?: string
          code?: string
          created_at?: string
          created_by?: string
          id?: string
          internal_description?: string | null
          lifecycle_status?: string
          name_ar?: string | null
          name_en?: string | null
          name_fr?: string
          name_pt?: string | null
          public_description_fr?: string | null
          public_usage_fr?: string | null
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "products_category_id_fkey"
            columns: ["category_id"]
            isOneToOne: false
            referencedRelation: "product_categories"
            referencedColumns: ["id"]
          },
        ]
      }
      projects: {
        Row: {
          code: string
          created_at: string
          description: string | null
          id: string
          name: string
          organization_id: string
        }
        ComputedFields: never
        Insert: {
          code: string
          created_at?: string
          description?: string | null
          id?: string
          name: string
          organization_id: string
        }
        Update: {
          code?: string
          created_at?: string
          description?: string | null
          id?: string
          name?: string
          organization_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "projects_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      protocol_versions: {
        Row: {
          content: string | null
          created_at: string
          id: string
          organization_id: string
          parameters: NonNullable<Json>
          protocol_id: string
          version: string
        }
        ComputedFields: never
        Insert: {
          content?: string | null
          created_at?: string
          id?: string
          organization_id: string
          parameters?: NonNullable<Json>
          protocol_id: string
          version: string
        }
        Update: {
          content?: string | null
          created_at?: string
          id?: string
          organization_id?: string
          parameters?: NonNullable<Json>
          protocol_id?: string
          version?: string
        }
        Relationships: [
          {
            foreignKeyName: "protocol_versions_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "protocol_versions_organization_id_protocol_id_fkey"
            columns: ["organization_id", "protocol_id"]
            isOneToOne: false
            referencedRelation: "protocols"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      protocols: {
        Row: {
          code: string
          created_at: string
          description: string | null
          id: string
          name: string
          organization_id: string
          protocol_type: string | null
        }
        ComputedFields: never
        Insert: {
          code: string
          created_at?: string
          description?: string | null
          id?: string
          name: string
          organization_id: string
          protocol_type?: string | null
        }
        Update: {
          code?: string
          created_at?: string
          description?: string | null
          id?: string
          name?: string
          organization_id?: string
          protocol_type?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "protocols_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      provenance: {
        Row: {
          action: string
          actor_user_id: string | null
          context: NonNullable<Json>
          id: string
          method: string | null
          occurred_at: string
          organization_id: string
          source_id: string | null
          source_type: string | null
          target_id: string
          target_type: string
        }
        ComputedFields: never
        Insert: {
          action: string
          actor_user_id?: string | null
          context?: NonNullable<Json>
          id?: string
          method?: string | null
          occurred_at?: string
          organization_id: string
          source_id?: string | null
          source_type?: string | null
          target_id: string
          target_type: string
        }
        Update: {
          action?: string
          actor_user_id?: string | null
          context?: NonNullable<Json>
          id?: string
          method?: string | null
          occurred_at?: string
          organization_id?: string
          source_id?: string | null
          source_type?: string | null
          target_id?: string
          target_type?: string
        }
        Relationships: [
          {
            foreignKeyName: "provenance_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      public_dataset_records: {
        Row: {
          dataset_id: string
          id: string
          public_payload: NonNullable<Json>
          published_at: string
          record_key: string
          schema_version: string
        }
        ComputedFields: never
        Insert: {
          dataset_id: string
          id?: string
          public_payload: NonNullable<Json>
          published_at?: string
          record_key: string
          schema_version?: string
        }
        Update: {
          dataset_id?: string
          id?: string
          public_payload?: NonNullable<Json>
          published_at?: string
          record_key?: string
          schema_version?: string
        }
        Relationships: [
          {
            foreignKeyName: "public_dataset_records_dataset_id_fkey"
            columns: ["dataset_id"]
            isOneToOne: false
            referencedRelation: "commons_datasets"
            referencedColumns: ["id"]
          },
        ]
      }
      quality_checks: {
        Row: {
          check_type: string
          checked_at: string
          checked_by: string
          created_at: string
          id: string
          internal_notes: string | null
          lot_id: string
          result: string
          reviewed_at: string | null
          reviewed_by: string | null
        }
        ComputedFields: never
        Insert: {
          check_type: string
          checked_at?: string
          checked_by: string
          created_at?: string
          id?: string
          internal_notes?: string | null
          lot_id: string
          result: string
          reviewed_at?: string | null
          reviewed_by?: string | null
        }
        Update: {
          check_type?: string
          checked_at?: string
          checked_by?: string
          created_at?: string
          id?: string
          internal_notes?: string | null
          lot_id?: string
          result?: string
          reviewed_at?: string | null
          reviewed_by?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "quality_checks_lot_id_fkey"
            columns: ["lot_id"]
            isOneToOne: false
            referencedRelation: "lots"
            referencedColumns: ["id"]
          },
        ]
      }
      results: {
        Row: {
          code: string
          created_at: string
          experiment_id: string | null
          experimental_unit_id: string | null
          id: string
          organization_id: string
          quality_state: Database["public"]["Enums"]["quality_state"]
          result_type: string | null
          value: NonNullable<Json>
        }
        ComputedFields: never
        Insert: {
          code: string
          created_at?: string
          experiment_id?: string | null
          experimental_unit_id?: string | null
          id?: string
          organization_id: string
          quality_state?: Database["public"]["Enums"]["quality_state"]
          result_type?: string | null
          value?: NonNullable<Json>
        }
        Update: {
          code?: string
          created_at?: string
          experiment_id?: string | null
          experimental_unit_id?: string | null
          id?: string
          organization_id?: string
          quality_state?: Database["public"]["Enums"]["quality_state"]
          result_type?: string | null
          value?: NonNullable<Json>
        }
        Relationships: [
          {
            foreignKeyName: "results_organization_id_experiment_id_fkey"
            columns: ["organization_id", "experiment_id"]
            isOneToOne: false
            referencedRelation: "experiments"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "results_organization_id_experimental_unit_id_fkey"
            columns: ["organization_id", "experimental_unit_id"]
            isOneToOne: false
            referencedRelation: "experimental_units"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "results_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      samples: {
        Row: {
          code: string
          collected_at: string | null
          created_at: string
          culture_id: string | null
          id: string
          material_id: string | null
          metadata: NonNullable<Json>
          order_id: string | null
          organization_id: string
          parent_sample_id: string | null
        }
        ComputedFields: never
        Insert: {
          code: string
          collected_at?: string | null
          created_at?: string
          culture_id?: string | null
          id?: string
          material_id?: string | null
          metadata?: NonNullable<Json>
          order_id?: string | null
          organization_id: string
          parent_sample_id?: string | null
        }
        Update: {
          code?: string
          collected_at?: string | null
          created_at?: string
          culture_id?: string | null
          id?: string
          material_id?: string | null
          metadata?: NonNullable<Json>
          order_id?: string | null
          organization_id?: string
          parent_sample_id?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "samples_order_fk"
            columns: ["organization_id", "order_id"]
            isOneToOne: false
            referencedRelation: "orders"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "samples_organization_id_culture_id_fkey"
            columns: ["organization_id", "culture_id"]
            isOneToOne: false
            referencedRelation: "cultures"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "samples_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "samples_organization_id_material_id_fkey"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "materials"
            referencedColumns: ["organization_id", "id"]
          },
          {
            foreignKeyName: "samples_organization_id_material_id_fkey"
            columns: ["organization_id", "material_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organization_id", "material_id"]
          },
          {
            foreignKeyName: "samples_organization_id_parent_sample_id_fkey"
            columns: ["organization_id", "parent_sample_id"]
            isOneToOne: false
            referencedRelation: "samples"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      service_plans: {
        Row: {
          active: boolean
          billing_interval: string | null
          code: string
          created_at: string
          currency_code: string | null
          data_contribution_required: boolean
          description: string | null
          id: string
          metadata: NonNullable<Json>
          mode: string
          name: string
          price_amount: number | null
          support_included: boolean
        }
        ComputedFields: never
        Insert: {
          active?: boolean
          billing_interval?: string | null
          code: string
          created_at?: string
          currency_code?: string | null
          data_contribution_required?: boolean
          description?: string | null
          id?: string
          metadata?: NonNullable<Json>
          mode: string
          name: string
          price_amount?: number | null
          support_included?: boolean
        }
        Update: {
          active?: boolean
          billing_interval?: string | null
          code?: string
          created_at?: string
          currency_code?: string | null
          data_contribution_required?: boolean
          description?: string | null
          id?: string
          metadata?: NonNullable<Json>
          mode?: string
          name?: string
          price_amount?: number | null
          support_included?: boolean
        }
        Relationships: []
      }
      sharing_consents: {
        Row: {
          consented_at: string | null
          consented_by: string | null
          created_at: string
          deidentification_profile: string | null
          id: string
          metadata: NonNullable<Json>
          organization_id: string
          scope_id: string
          scope_type: string
          state: Database["public"]["Enums"]["sharing_state"]
          withdrawn_at: string | null
        }
        ComputedFields: never
        Insert: {
          consented_at?: string | null
          consented_by?: string | null
          created_at?: string
          deidentification_profile?: string | null
          id?: string
          metadata?: NonNullable<Json>
          organization_id: string
          scope_id: string
          scope_type: string
          state?: Database["public"]["Enums"]["sharing_state"]
          withdrawn_at?: string | null
        }
        Update: {
          consented_at?: string | null
          consented_by?: string | null
          created_at?: string
          deidentification_profile?: string | null
          id?: string
          metadata?: NonNullable<Json>
          organization_id?: string
          scope_id?: string
          scope_type?: string
          state?: Database["public"]["Enums"]["sharing_state"]
          withdrawn_at?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "sharing_consents_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      store_checkout_rate_limits: {
        Row: {
          fingerprint: string
          request_count: number
          updated_at: string
          window_started_at: string
        }
        ComputedFields: never
        Insert: {
          fingerprint: string
          request_count: number
          updated_at?: string
          window_started_at: string
        }
        Update: {
          fingerprint?: string
          request_count?: number
          updated_at?: string
          window_started_at?: string
        }
        Relationships: []
      }
      store_order_items: {
        Row: {
          created_at: string
          id: string
          line_total_dzd: number | null
          order_id: string
          price_confirmed: boolean
          product_code: string
          product_family: string
          product_title: string
          quantity: number
          unit_price_dzd: number | null
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          id?: string
          line_total_dzd?: number | null
          order_id: string
          price_confirmed?: boolean
          product_code: string
          product_family: string
          product_title: string
          quantity: number
          unit_price_dzd?: number | null
        }
        Update: {
          created_at?: string
          id?: string
          line_total_dzd?: number | null
          order_id?: string
          price_confirmed?: boolean
          product_code?: string
          product_family?: string
          product_title?: string
          quantity?: number
          unit_price_dzd?: number | null
        }
        Relationships: [
          {
            foreignKeyName: "store_order_items_order_id_fkey"
            columns: ["order_id"]
            isOneToOne: false
            referencedRelation: "store_orders"
            referencedColumns: ["id"]
          },
        ]
      }
      store_orders: {
        Row: {
          created_at: string
          customer_email: string | null
          customer_message: string | null
          customer_name: string
          customer_organization: string | null
          customer_phone: string
          customer_wilaya: string | null
          delivery_mode: string
          estimated_total_dzd: number | null
          id: string
          locale: string
          notion_page_id: string | null
          notion_sync_attempts: number
          notion_sync_error: string | null
          notion_sync_lock_token: string | null
          notion_sync_locked_until: string | null
          notion_sync_next_attempt_at: string | null
          notion_sync_status: string
          notion_synced_at: string | null
          order_ref: string
          request_id: string
          status: string
          total_quantity: number
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          customer_email?: string | null
          customer_message?: string | null
          customer_name: string
          customer_organization?: string | null
          customer_phone: string
          customer_wilaya?: string | null
          delivery_mode: string
          estimated_total_dzd?: number | null
          id?: string
          locale?: string
          notion_page_id?: string | null
          notion_sync_attempts?: number
          notion_sync_error?: string | null
          notion_sync_lock_token?: string | null
          notion_sync_locked_until?: string | null
          notion_sync_next_attempt_at?: string | null
          notion_sync_status?: string
          notion_synced_at?: string | null
          order_ref: string
          request_id: string
          status?: string
          total_quantity?: number
          updated_at?: string
        }
        Update: {
          created_at?: string
          customer_email?: string | null
          customer_message?: string | null
          customer_name?: string
          customer_organization?: string | null
          customer_phone?: string
          customer_wilaya?: string | null
          delivery_mode?: string
          estimated_total_dzd?: number | null
          id?: string
          locale?: string
          notion_page_id?: string | null
          notion_sync_attempts?: number
          notion_sync_error?: string | null
          notion_sync_lock_token?: string | null
          notion_sync_locked_until?: string | null
          notion_sync_next_attempt_at?: string | null
          notion_sync_status?: string
          notion_synced_at?: string | null
          order_ref?: string
          request_id?: string
          status?: string
          total_quantity?: number
          updated_at?: string
        }
        Relationships: []
      }
      strains: {
        Row: {
          created_at: string
          designation: string | null
          id: string
          metadata: NonNullable<Json>
          organism_id: string
          organization_id: string
          origin: string | null
          source_description: string | null
          strain_code: string
          supplier: string | null
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          designation?: string | null
          id?: string
          metadata?: NonNullable<Json>
          organism_id: string
          organization_id: string
          origin?: string | null
          source_description?: string | null
          strain_code: string
          supplier?: string | null
        }
        Update: {
          created_at?: string
          designation?: string | null
          id?: string
          metadata?: NonNullable<Json>
          organism_id?: string
          organization_id?: string
          origin?: string | null
          source_description?: string | null
          strain_code?: string
          supplier?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "strains_organism_id_fkey"
            columns: ["organism_id"]
            isOneToOne: false
            referencedRelation: "organisms"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "strains_organism_id_fkey"
            columns: ["organism_id"]
            isOneToOne: false
            referencedRelation: "v_culture_creation_options"
            referencedColumns: ["organism_id"]
          },
          {
            foreignKeyName: "strains_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      substrate_treatment_readings: {
        Row: {
          created_at: string
          id: string
          measured_at: string
          measurement_point: string
          note: string | null
          organization_id: string
          ph_value: number | null
          pressure_kpa: number | null
          temperature_c: number | null
          treatment_run_id: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          id?: string
          measured_at: string
          measurement_point?: string
          note?: string | null
          organization_id: string
          ph_value?: number | null
          pressure_kpa?: number | null
          temperature_c?: number | null
          treatment_run_id: string
        }
        Update: {
          created_at?: string
          id?: string
          measured_at?: string
          measurement_point?: string
          note?: string | null
          organization_id?: string
          ph_value?: number | null
          pressure_kpa?: number | null
          temperature_c?: number | null
          treatment_run_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "substrate_treatment_readings_run_fk"
            columns: ["organization_id", "treatment_run_id"]
            isOneToOne: false
            referencedRelation: "substrate_treatment_runs"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      substrate_treatment_runs: {
        Row: {
          batch_load_mass_kg: number | null
          completed_at: string | null
          contamination_observation: string | null
          cooled_to_temperature_c: number | null
          cooling_completed_at: string | null
          cooling_method: string | null
          created_at: string
          deviations: NonNullable<Json>
          drain_duration_minutes: number | null
          equipment_label: string | null
          heat_up_duration_minutes: number | null
          hold_duration_minutes: number | null
          id: string
          measured_core_temperature_c: number | null
          operator_notes: string | null
          organization_id: string
          ph_solution: number | null
          pressure_kpa: number | null
          reached_target_at: string | null
          sensor_id: string | null
          started_at: string | null
          substrate_profile_id: string
          target_temperature_c: number | null
          treatment_agent: string | null
          treatment_label: string | null
          treatment_method: string
          treatment_status: string
          water_quality_notes: string | null
          water_to_substrate_ratio: number | null
          water_volume_l: number | null
        }
        ComputedFields: never
        Insert: {
          batch_load_mass_kg?: number | null
          completed_at?: string | null
          contamination_observation?: string | null
          cooled_to_temperature_c?: number | null
          cooling_completed_at?: string | null
          cooling_method?: string | null
          created_at?: string
          deviations?: NonNullable<Json>
          drain_duration_minutes?: number | null
          equipment_label?: string | null
          heat_up_duration_minutes?: number | null
          hold_duration_minutes?: number | null
          id?: string
          measured_core_temperature_c?: number | null
          operator_notes?: string | null
          organization_id: string
          ph_solution?: number | null
          pressure_kpa?: number | null
          reached_target_at?: string | null
          sensor_id?: string | null
          started_at?: string | null
          substrate_profile_id: string
          target_temperature_c?: number | null
          treatment_agent?: string | null
          treatment_label?: string | null
          treatment_method: string
          treatment_status?: string
          water_quality_notes?: string | null
          water_to_substrate_ratio?: number | null
          water_volume_l?: number | null
        }
        Update: {
          batch_load_mass_kg?: number | null
          completed_at?: string | null
          contamination_observation?: string | null
          cooled_to_temperature_c?: number | null
          cooling_completed_at?: string | null
          cooling_method?: string | null
          created_at?: string
          deviations?: NonNullable<Json>
          drain_duration_minutes?: number | null
          equipment_label?: string | null
          heat_up_duration_minutes?: number | null
          hold_duration_minutes?: number | null
          id?: string
          measured_core_temperature_c?: number | null
          operator_notes?: string | null
          organization_id?: string
          ph_solution?: number | null
          pressure_kpa?: number | null
          reached_target_at?: string | null
          sensor_id?: string | null
          started_at?: string | null
          substrate_profile_id?: string
          target_temperature_c?: number | null
          treatment_agent?: string | null
          treatment_label?: string | null
          treatment_method?: string
          treatment_status?: string
          water_quality_notes?: string | null
          water_to_substrate_ratio?: number | null
          water_volume_l?: number | null
        }
        Relationships: [
          {
            foreignKeyName: "substrate_treatment_runs_profile_fk"
            columns: ["organization_id", "substrate_profile_id"]
            isOneToOne: false
            referencedRelation: "batch_substrate_profiles"
            referencedColumns: ["organization_id", "id"]
          },
        ]
      }
      units: {
        Row: {
          code: string
          dimension: string
          factor: number | null
          is_linear: boolean
          label: string
          offset_value: number
        }
        ComputedFields: never
        Insert: {
          code: string
          dimension: string
          factor?: number | null
          is_linear?: boolean
          label: string
          offset_value?: number
        }
        Update: {
          code?: string
          dimension?: string
          factor?: number | null
          is_linear?: boolean
          label?: string
          offset_value?: number
        }
        Relationships: []
      }
      user_roles: {
        Row: {
          assigned_at: string
          assigned_by: string
          id: string
          revoked_at: string | null
          role: string
          user_id: string
        }
        ComputedFields: never
        Insert: {
          assigned_at?: string
          assigned_by: string
          id?: string
          revoked_at?: string | null
          role: string
          user_id: string
        }
        Update: {
          assigned_at?: string
          assigned_by?: string
          id?: string
          revoked_at?: string | null
          role?: string
          user_id?: string
        }
        Relationships: []
      }
      variables: {
        Row: {
          canonical_unit_code: string | null
          code: string
          description: string | null
          dimension: string
          label: string
        }
        ComputedFields: never
        Insert: {
          canonical_unit_code?: string | null
          code: string
          description?: string | null
          dimension: string
          label: string
        }
        Update: {
          canonical_unit_code?: string | null
          code?: string
          description?: string | null
          dimension?: string
          label?: string
        }
        Relationships: [
          {
            foreignKeyName: "variables_canonical_unit_fk"
            columns: ["canonical_unit_code"]
            isOneToOne: false
            referencedRelation: "units"
            referencedColumns: ["code"]
          },
        ]
      }
    }
    Views: {
      v_culture_creation_options: {
        Row: {
          biological_domain: string | null
          common_name: string | null
          generation: number | null
          material_code: string | null
          material_id: string | null
          material_state: Database["public"]["Enums"]["material_state"] | null
          organism_id: string | null
          organization_id: string | null
          scientific_name: string | null
          strain_code: string | null
          strain_designation: string | null
          strain_id: string | null
        }
        ComputedFields: never
        Relationships: [
          {
            foreignKeyName: "materials_organization_id_fkey"
            columns: ["organization_id"]
            isOneToOne: false
            referencedRelation: "organizations"
            referencedColumns: ["id"]
          },
        ]
      }
      v_culture_creation_reference: {
        Row: {
          code: string | null
          extra_code: string | null
          label: string | null
          parent_code: string | null
          reference_type: string | null
        }
        ComputedFields: never
        Relationships: []
      }
    }
    Functions: {
      acquire_culture_notion_sync_lock: {
        Args: {
          p_culture_id: string
          p_lease_seconds?: number
          p_lock_token: string
          p_organization_id: string
        }
        Returns: boolean
      }
      advance_batch_stage: {
        Args: { p_batch_id: string; p_expected_stage: string }
        Returns: {
          batch_id: string
          completed_stage: string
          current_stage: string
          next_stage: string
          status: string
        }[]
      }
      approve_alert_with_audit: {
        Args: { p_actor_id: string; p_alert_id: string }
        Returns: string
      }
      archive_document_with_audit: {
        Args: { p_actor_id: string; p_document_id: string }
        Returns: string
      }
      claim_engine_job: {
        Args: { p_lease_seconds?: number; p_worker_id: string }
        Returns: {
          attempt: number
          contract_version: string
          engine_code: string
          job_id: string
          lease_expires_at: string
          lease_token: string
          max_attempts: number
          organization_id: string
          payload: Json
        }[]
      }
      claim_store_order_sync: { Args: { p_limit?: number }; Returns: Json[] }
      classify_legacy_biological_domain: {
        Args: {
          p_domain: string
          p_organization_id: string
          p_reason: string
          p_target_id: string
          p_target_type: string
        }
        Returns: Json
      }
      complete_store_order_sync: {
        Args: {
          p_lock_token: string
          p_notion_page_id: string
          p_order_id: string
        }
        Returns: boolean
      }
      consume_store_rate_limit: {
        Args: {
          p_fingerprint: string
          p_limit?: number
          p_window_seconds?: number
        }
        Returns: boolean
      }
      create_alert_draft_with_audit: {
        Args: {
          p_actor_id: string
          p_incident_id: string
          p_public_summary: string
          p_public_title: string
        }
        Returns: string
      }
      create_batch_with_stages: {
        Args: {
          p_batch_code: string
          p_batch_type: string
          p_culture_id?: string
          p_environment_id?: string
          p_location_id?: string
          p_material_id?: string
          p_name: string
          p_organization_id: string
          p_planned_at?: string
          p_protocol_version_id?: string
          p_quantity_planned?: number
          p_quantity_unit_code?: string
          p_stages?: string[]
        }
        Returns: {
          batch_code: string
          batch_type: string
          completed_at: string | null
          created_at: string
          culture_id: string | null
          current_stage: string | null
          environment_id: string | null
          id: string
          location_id: string | null
          material_id: string | null
          metadata: NonNullable<Json>
          name: string
          organization_id: string
          planned_at: string | null
          protocol_version_id: string | null
          quantity_actual: number | null
          quantity_planned: number | null
          quantity_unit_code: string | null
          started_at: string | null
          status: string
        }
        SetofOptions: {
          from: "*"
          to: "batches"
          isOneToOne: true
          isSetofReturn: false
        }
      }
      create_culture_with_generation: {
        Args: {
          p_code: string
          p_culture_type: string
          p_environment_id?: string
          p_experiment_id?: string
          p_experimental_unit_id?: string
          p_metadata?: Json
          p_organization_id: string
          p_parent_culture_id?: string
          p_parent_material_id: string
          p_protocol_version_id?: string
          p_started_at?: string
        }
        Returns: Json
      }
      create_incident_with_audit: {
        Args: {
          p_actor_id: string
          p_internal_description: string
          p_lot_id: string
          p_product_id: string
          p_scope_type: string
          p_severity: string
          p_title: string
        }
        Returns: string
      }
      create_incident_with_scope_with_audit: {
        Args: {
          p_actor_id: string
          p_category_id: string
          p_internal_description: string
          p_lot_id: string
          p_product_id: string
          p_scope_type: string
          p_severity: string
          p_title: string
        }
        Returns: string
      }
      create_lot_with_audit: {
        Args: {
          p_actor_id: string
          p_expires_on: string
          p_internal_notes: string
          p_lot_code: string
          p_manufactured_on: string
          p_product_id: string
          p_quantity: number
          p_quantity_unit: string
        }
        Returns: string
      }
      create_passport_draft_with_audit: {
        Args: { p_actor_id: string; p_lot_id: string; p_qr_token_hash: string }
        Returns: string
      }
      create_product_with_audit: {
        Args: {
          p_actor_id: string
          p_category_id: string
          p_code: string
          p_internal_description: string
          p_name_ar: string
          p_name_en: string
          p_name_fr: string
          p_name_pt: string
        }
        Returns: string
      }
      create_product_with_public_info_with_audit: {
        Args: {
          p_actor_id: string
          p_category_id: string
          p_code: string
          p_internal_description: string
          p_name_ar: string
          p_name_en: string
          p_name_fr: string
          p_name_pt: string
          p_public_description_fr: string
          p_public_usage_fr: string
        }
        Returns: string
      }
      create_store_order: {
        Args: {
          p_customer: Json
          p_items: Json
          p_locale?: string
          p_request_id: string
        }
        Returns: Json
      }
      enqueue_engine_job: {
        Args: {
          p_contract_version: string
          p_correlation_id?: string
          p_engine_code: string
          p_idempotency_key?: string
          p_organization_id: string
          p_parent_job_id?: string
          p_payload: Json
          p_priority?: number
        }
        Returns: string
      }
      fail_store_order_sync: {
        Args: { p_error: string; p_lock_token: string; p_order_id: string }
        Returns: boolean
      }
      finish_engine_job: {
        Args: {
          p_error?: Json
          p_job_id: string
          p_lease_token: string
          p_output?: Json
          p_retry_delay_seconds?: number
          p_status: string
        }
        Returns: undefined
      }
      get_biological_domain_admin_context: {
        Args: { p_organization_id: string }
        Returns: Json
      }
      heartbeat_engine_job: {
        Args: {
          p_job_id: string
          p_lease_seconds?: number
          p_lease_token: string
        }
        Returns: string
      }
      ingest_bal_json_record: {
        Args: {
          p_data: Json
          p_event: Json
          p_payload_sha256: string
          p_record_id: string
          p_record_type: string
        }
        Returns: Json
      }
      ingest_iot_payload: {
        Args: {
          p_device_id: string
          p_message_id: string
          p_payload_sha256: string
          p_readings: Json
        }
        Returns: Json
      }
      is_bal_json_variable_allowed: {
        Args: { p_domain: string; p_variable_code: string }
        Returns: boolean
      }
      move_batch_to_location: {
        Args: {
          p_batch_id: string
          p_environment_id?: string
          p_location_id: string
          p_note?: string
        }
        Returns: Json
      }
      publish_alert_with_audit: {
        Args: { p_actor_id: string; p_alert_id: string }
        Returns: string
      }
      publish_document_with_audit: {
        Args: { p_actor_id: string; p_document_id: string }
        Returns: string
      }
      publish_passport_with_audit: {
        Args: { p_actor_id: string; p_passport_id: string }
        Returns: number
      }
      record_batch_harvest: {
        Args: {
          p_batch_id: string
          p_note?: string
          p_quantity: number
          p_unit_code: string
        }
        Returns: string
      }
      record_biological_operation: {
        Args: {
          p_child_codes?: string[]
          p_details?: Json
          p_event_type: string
          p_note?: string
          p_occurred_at?: string
          p_organization_id: string
          p_parent_culture_id: string
        }
        Returns: Json
      }
      record_manual_measurement: {
        Args: { p_event: Json; p_measurement: Json }
        Returns: string
      }
      record_manual_observation: {
        Args: { p_event: Json; p_observation: Json }
        Returns: string
      }
      record_quality_check_with_audit: {
        Args: {
          p_actor_id: string
          p_check_type: string
          p_internal_notes: string
          p_lot_id: string
          p_result: string
        }
        Returns: string
      }
      register_document_upload_with_audit: {
        Args: {
          p_actor_id: string
          p_byte_size: number
          p_classification: string
          p_description: string
          p_lot_id: string
          p_mime_type: string
          p_original_filename: string
          p_product_id: string
          p_storage_path: string
          p_title: string
        }
        Returns: string
      }
      release_batch: {
        Args: { p_batch_id: string }
        Returns: {
          batch_code: string
          batch_type: string
          completed_at: string | null
          created_at: string
          culture_id: string | null
          current_stage: string | null
          environment_id: string | null
          id: string
          location_id: string | null
          material_id: string | null
          metadata: NonNullable<Json>
          name: string
          organization_id: string
          planned_at: string | null
          protocol_version_id: string | null
          quantity_actual: number | null
          quantity_planned: number | null
          quantity_unit_code: string | null
          started_at: string | null
          status: string
        }
        SetofOptions: {
          from: "*"
          to: "batches"
          isOneToOne: true
          isSetofReturn: false
        }
      }
      release_culture_notion_sync_lock: {
        Args: { p_culture_id: string; p_lock_token: string }
        Returns: boolean
      }
      release_lot_with_audit: {
        Args: { p_actor_id: string; p_lot_id: string }
        Returns: string
      }
      resolve_bal_json_domain: {
        Args: {
          p_batch_id?: string
          p_culture_id?: string
          p_organization_id: string
          p_plant_culture_id?: string
        }
        Returns: string
      }
      resolve_material_biological_domain: {
        Args: { p_material_id: string; p_organization_id: string }
        Returns: string
      }
      review_quality_check_with_audit: {
        Args: { p_actor_id: string; p_check_id: string }
        Returns: string
      }
      revoke_passport_with_audit: {
        Args: { p_actor_id: string; p_passport_id: string }
        Returns: string
      }
      rotate_passport_token_with_audit: {
        Args: {
          p_actor_id: string
          p_passport_id: string
          p_qr_token_hash: string
        }
        Returns: string
      }
      transition_lot_with_audit: {
        Args: {
          p_actor_id: string
          p_lot_id: string
          p_new_status: string
          p_reason: string
        }
        Returns: string
      }
      unpublish_document_with_audit: {
        Args: { p_actor_id: string; p_document_id: string }
        Returns: string
      }
      update_incident_with_audit: {
        Args: {
          p_actor_id: string
          p_corrective_actions: string
          p_incident_id: string
          p_root_cause: string
          p_status: string
        }
        Returns: string
      }
      update_product_public_info_with_audit: {
        Args: {
          p_actor_id: string
          p_product_id: string
          p_public_description_fr: string
          p_public_usage_fr: string
        }
        Returns: string
      }
      verify_engine_worker_cron_secret: {
        Args: { p_secret: string }
        Returns: boolean
      }
      verify_nasa_power_cron_secret: {
        Args: { p_candidate: string }
        Returns: boolean
      }
    }
    Enums: {
      evidence_level: "L0" | "L1" | "L2" | "L3" | "L4" | "L5"
      material_state: "active" | "archived" | "depleted" | "discarded"
      member_role: "owner" | "admin" | "member" | "viewer"
      migration_status:
        | "pending"
        | "validated"
        | "migrated"
        | "merged"
        | "derived"
        | "deprecated"
        | "split"
        | "error"
      quality_state: "raw" | "controlled" | "validated" | "excluded"
      sharing_state: "private" | "shareable" | "consented" | "withdrawn"
    }
    CompositeTypes: {
      [_ in never]: never
    }
  }
}

type DatabaseWithoutInternals = Omit<Database, "__InternalSupabase">

type DefaultSchema = DatabaseWithoutInternals[Extract<keyof Database, "public">]

export type Tables<
  DefaultSchemaTableNameOrOptions extends
    | keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends (DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
        DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])
    : never) = never,
> = DefaultSchemaTableNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
      DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])[TableName] extends {
      Row: infer R
    }
    ? R
    : never
  : DefaultSchemaTableNameOrOptions extends keyof (DefaultSchema["Tables"] &
        DefaultSchema["Views"])
    ? (DefaultSchema["Tables"] &
        DefaultSchema["Views"])[DefaultSchemaTableNameOrOptions] extends {
        Row: infer R
      }
      ? R
      : never
    : never

export type TablesInsert<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends (DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never) = never,
> = DefaultSchemaTableNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Insert: infer I
    }
    ? I
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
    ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
        Insert: infer I
      }
      ? I
      : never
    : never

export type TablesUpdate<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends (DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never) = never,
> = DefaultSchemaTableNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Update: infer U
    }
    ? U
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
    ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
        Update: infer U
      }
      ? U
      : never
    : never

export type Enums<
  DefaultSchemaEnumNameOrOptions extends
    | keyof DefaultSchema["Enums"]
    | { schema: keyof DatabaseWithoutInternals },
  EnumName extends (DefaultSchemaEnumNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"]
    : never) = never,
> = DefaultSchemaEnumNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"][EnumName]
  : DefaultSchemaEnumNameOrOptions extends keyof DefaultSchema["Enums"]
    ? DefaultSchema["Enums"][DefaultSchemaEnumNameOrOptions]
    : never

export type CompositeTypes<
  PublicCompositeTypeNameOrOptions extends
    | keyof DefaultSchema["CompositeTypes"]
    | { schema: keyof DatabaseWithoutInternals },
  CompositeTypeName extends (PublicCompositeTypeNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"]
    : never) = never,
> = PublicCompositeTypeNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"][CompositeTypeName]
  : PublicCompositeTypeNameOrOptions extends keyof DefaultSchema["CompositeTypes"]
    ? DefaultSchema["CompositeTypes"][PublicCompositeTypeNameOrOptions]
    : never

export const Constants = {
  public: {
    Enums: {
      evidence_level: ["L0", "L1", "L2", "L3", "L4", "L5"],
      material_state: ["active", "archived", "depleted", "discarded"],
      member_role: ["owner", "admin", "member", "viewer"],
      migration_status: [
        "pending",
        "validated",
        "migrated",
        "merged",
        "derived",
        "deprecated",
        "split",
        "error",
      ],
      quality_state: ["raw", "controlled", "validated", "excluded"],
      sharing_state: ["private", "shareable", "consented", "withdrawn"],
    },
  },
} as const
